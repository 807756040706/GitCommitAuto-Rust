/** Capture output ownership before Git runs; finish only after every repository succeeds. */
export type CommitCompletion = () => Promise<boolean>;
type Participant = (root: string | null, message: string) => Promise<CommitCompletion | null>;
const participants = new Set<Participant>();
export function registerCommitCompletion(participant: Participant): () => void {
  participants.add(participant);
  return () => {
    participants.delete(participant);
  };
}
export async function prepareCommitCompletion(root: string | null, message: string): Promise<CommitCompletion> {
  const prepared = await Promise.allSettled([...participants].map(async (prepare) => prepare(root, message)));
  return async () => {
    const cleared = await Promise.allSettled(
      prepared.map(async (result) => (result.status === "fulfilled" && result.value ? result.value() : false)),
    );
    return cleared.some((result) => result.status === "fulfilled" && result.value);
  };
}
