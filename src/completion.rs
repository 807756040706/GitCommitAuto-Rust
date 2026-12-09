//! Observe a checked commit through official before-commit and VCS events.
//! Ambiguous history changes retain output instead of guessing that a commit succeeded.
use openidea_plugin::{CommitDraft, Error, Invocation, host};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Serialize, Deserialize)]
struct Receipt {
    digest: String,
    head: String,
    parents: Vec<String>,
    message: String,
    amend: bool,
    branch: Option<String>,
    #[serde(default)]
    reflog: Option<(usize, String)>,
    #[serde(default)]
    captured_at: u64,
    #[serde(default)]
    preview_cleared: bool,
}

pub fn capture(draft: &CommitDraft, ctx: &Invocation) -> Result<(), Error> {
    let (project, key) = crate::project_key(ctx)?;
    let receipt_key = format!("commit-receipt-{key}");
    host::storage::delete(&receipt_key)?;
    let root = project.root()?;
    // The official history API is project-scoped. Multi-root commits cannot be
    // attributed reliably, so they keep their preview for explicit review.
    if draft.message.trim().is_empty() || draft.changes.iter().any(|c| c.repository != root) {
        return Ok(());
    }
    let Some(raw) = host::storage::get(&key)? else {
        return Ok(());
    };
    if crate::domain::ProjectState::decode(&raw)?
        .body
        .trim()
        .is_empty()
    {
        return Ok(());
    }
    let head = project.vcs_log(None, 1)?.into_iter().next();
    let receipt = Receipt {
        digest: crate::domain::hash(&raw),
        head: head.as_ref().map(|h| h.id.clone()).unwrap_or_default(),
        parents: head.map(|h| h.parents).unwrap_or_default(),
        message: draft.message.trim().into(),
        amend: draft.amend,
        branch: project.vcs_status()?.and_then(|s| s.branch),
        captured_at: now(),
        preview_cleared: false,
        reflog: project
            .read_bytes(".git/logs/HEAD")
            .ok()
            .filter(|b| b.ends_with(b"\n"))
            .map(|b| (b.len(), bytes_hash(&b))),
    };
    host::storage::set(
        &receipt_key,
        &serde_json::to_string(&receipt).map_err(|_| Error::Invalid("提交回执无效".into()))?,
    )
}

pub fn finish(ctx: &Invocation) -> Result<bool, Error> {
    let (project, key) = crate::project_key(ctx)?;
    let receipt_key = format!("commit-receipt-{key}");
    let Some(raw_receipt) = host::storage::get(&receipt_key)? else {
        return Ok(false);
    };
    let mut receipt: Receipt =
        serde_json::from_str(&raw_receipt).map_err(|_| Error::Invalid("提交回执无效".into()))?;
    if now()
        .checked_sub(receipt.captured_at)
        .is_none_or(|age| age > 60)
    {
        host::storage::delete(&receipt_key)?;
        return Ok(false);
    }
    let Some(raw) = host::storage::get(&key)? else {
        return Ok(false);
    };
    if crate::domain::hash(&raw) != receipt.digest {
        host::storage::delete(&receipt_key)?;
        return Ok(false);
    }
    let Some(head) = project.vcs_log(None, 1)?.into_iter().next() else {
        return Ok(false);
    };
    if head.id == receipt.head {
        return Ok(false);
    }
    let direct = if receipt.amend {
        head.parents == receipt.parents
    } else if receipt.head.is_empty() {
        head.parents.is_empty()
    } else {
        head.parents.first() == Some(&receipt.head)
    };
    let message = if head.body.trim().is_empty() {
        head.subject.clone()
    } else {
        format!("{}\n\n{}", head.subject.trim(), head.body.trim())
    };
    if !direct || message.trim() != receipt.message {
        host::storage::delete(&receipt_key)?;
        return Ok(false);
    }
    if project.vcs_status()?.and_then(|s| s.branch) != receipt.branch {
        host::storage::delete(&receipt_key)?;
        return Ok(false);
    }
    // History alone also changes on checkout/reset. Require a single append to
    // the on-disk HEAD reflog proving an actual commit since this check ran.
    // Linked worktrees, missing/rotated logs and ambiguous operations retain drafts.
    if !committed_reflog(&project, &receipt, &head.id) {
        host::storage::delete(&receipt_key)?;
        return Ok(false);
    }
    // Commit success is proven above, independently of the remaining checked
    // files. The host may select uncommitted/new files immediately after commit.
    // Native text and this result are cleared independently; newer user text
    // never prevents removal of the old plugin preview.
    let native = (|| {
        let draft = host::pending_commit()?.ok_or(Error::Stale)?;
        if draft.message.trim() == receipt.message && (!draft.amend || receipt.amend) {
            host::set_commit_message(draft.revision, "")?;
        }
        Ok::<(), Error>(())
    })();
    if !receipt.preview_cleared {
        crate::save(&key, &crate::domain::ProjectState::fresh())?;
        receipt.preview_cleared = true;
        receipt.digest = crate::domain::hash(&host::storage::get(&key)?.ok_or(Error::Stale)?);
        // A transient native write failure may retry without clearing a newer
        // generated result. Persist the identity of the now-empty preview.
        host::storage::set(
            &receipt_key,
            &serde_json::to_string(&receipt).map_err(|_| Error::Invalid("提交回执无效".into()))?,
        )?;
        host::refresh_view(crate::VIEW);
    }
    native?;
    host::storage::delete(&receipt_key)?;
    Ok(true)
}

fn committed_reflog(project: &host::Project, receipt: &Receipt, head: &str) -> bool {
    let Some((len, digest)) = &receipt.reflog else {
        return false;
    };
    let Ok(bytes) = project.read_bytes(".git/logs/HEAD") else {
        return false;
    };
    if bytes.len() <= *len || bytes_hash(&bytes[..*len]) != *digest {
        return false;
    }
    let Ok(append) = std::str::from_utf8(&bytes[*len..]) else {
        return false;
    };
    let mut lines = append.lines();
    let Some(line) = lines.next() else {
        return false;
    };
    if lines.next().is_some() || !append.ends_with('\n') {
        return false;
    }
    let Some((metadata, operation)) = line.split_once('\t') else {
        return false;
    };
    let mut ids = metadata.split_whitespace();
    let old = ids.next().unwrap_or("");
    let new = ids.next().unwrap_or("");
    let old_matches = old == receipt.head
        || (receipt.head.is_empty() && old.len() >= 40 && old.chars().all(|c| c == '0'));
    let expected = if receipt.amend {
        "commit (amend): "
    } else if receipt.head.is_empty() {
        "commit (initial): "
    } else {
        "commit: "
    };
    old_matches && new == head && operation.starts_with(expected)
}

fn bytes_hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
