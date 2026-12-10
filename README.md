# Git Commit Auto for OpenIDEA

[简体中文](#zh-cn) · [繁體中文](#zh-tw) · [English](#en) · [한국어](#ko) · [Français](#fr) · [Polski](#pl) · [Português](#pt-br) · [Español](#es) · [Türkçe](#tr) · [Русский](#ru)

[更新记录 / Changelog](CHANGELOG.md) · [Download](https://github.com/807756040706/GitCommitAuto-Rust/releases) · [Development, permissions & compatibility](https://github.com/807756040706/GitCommitAuto-Rust/blob/main/docs/开发说明.md) · [IDEA edition](https://plugins.jetbrains.com/plugin/31997-git-commit-auto)

<a id="zh-cn"></a>

## 简体中文

Git Commit Auto 是为 OpenIDEA 开发的 AI 提交信息自动生成与自定义迭代标签管理插件，适配日常开发、问题修复、项目阶段和不同需求迭代。根据 Commit 面板中勾选的变更生成提交信息，在同一面板中查看只读正文、预览标签前缀，并填入 Commit 窗口。

- **按勾选变更生成**：只分析选中的文件和代码片段，默认提示词引导模型生成 Conventional Commits 格式的信息。
- **实时流式输出**：随 API 返回内容持续显示结果，支持取消生成。
- **自定义 API 配置**：填写兼容 OpenAI Chat Completions 的 API 地址、密钥和模型名称，可保存多套配置。“保存”仅保存配置，不校验连接；“校验并保存”在连接校验成功后保存。反复点击新增不会创建多条空配置。
- **全局迭代标签**：按不同场景或需求迭代创建标签，如「日常维护」「紧急修复」「订单重构 2.0」。标签列表与选中项在所有项目间共享。可选择是否拼接 `[标签]` 前缀；切换标签时更新预览及仍由插件管理的 Commit 草稿，保留手动修改。
- **三段式操作面板**：标签、正文、拼接标签预览分别展示。正文和预览都支持复制与填入 Commit 窗口。
- **可选自动操作**：支持打开插件面板时自动生成、打开 Commit 窗口时在消息为空的情况下生成并填入，以及生成后自动复制。
- **语言与提示词**：界面跟随 OpenIDEA 语言，未翻译文本显示英文。提交信息可独立选择中文或英文，也可使用自定义系统提示词。
- **密钥存储**：API 密钥保存在操作系统密钥链中。生成时，提示词与勾选的变更会发送到配置的 API 服务；连接校验不发送项目内容。

使用方法：安装插件后，从面板打开「设置」，新增 API 配置并点击「校验并保存」。在 Commit 面板勾选变更，生成并检查结果后填入提交信息。

**「提交」按钮用所选正文或预览完整覆盖 Commit 消息，不执行 Git 提交。** Commit 中的手动修改不会回传到插件面板。 授予“执行 IDE 命令”权限后，会自动打开侧栏式 Commit 并聚焦消息；独立弹窗模式或权限不可用时仍需手动打开。实际提交与推送由你在 OpenIDEA 中完成。

当前版本适配官方 OpenIDEA 0.1.58（插件 API 1.21），无需修改主程序。设置与标签全局共享，生成结果按项目保存。

### 界面预览

点击截图可查看原图。

**自动生成与 API 设置**

在设置中启用「面板自动生成」或「提交窗口自动填充」，按工作习惯自动生成提交信息；也可开启自动复制、切换标签拼接方式，并配置 API 与自定义提示词。通过快捷键或菜单打开 Commit 时，自动填充只处理空白消息，保留已有手动草稿。

[![自动生成、API 配置与自定义提示词设置](https://raw.githubusercontent.com/807756040706/GitCommitAuto-Rust/main/docs/screenshots/settings.png)](https://raw.githubusercontent.com/807756040706/GitCommitAuto-Rust/main/docs/screenshots/settings.png)

**自定义场景与需求迭代标签**

为日常维护、紧急修复、不同项目或需求迭代创建自定义标签。标签在项目间共享，选中后可将 `[标签]` 前缀与生成正文组合，分别预览、复制或填入 Commit。右上角「设置」打开配置面板。

[![自定义标签与正文、带标签预览面板](https://raw.githubusercontent.com/807756040706/GitCommitAuto-Rust/main/docs/screenshots/iteration-tags.png)](https://raw.githubusercontent.com/807756040706/GitCommitAuto-Rust/main/docs/screenshots/iteration-tags.png)

**Commit 工具栏生成入口**

在 Commit 面板勾选要提交的变更后，点击箭头标出的 Git Commit Auto 图标，手动生成提交信息。截图展示按钮位置；没有勾选变更时不会生成。

[![Commit 消息工具栏中的 Git Commit Auto 生成按钮](https://raw.githubusercontent.com/807756040706/GitCommitAuto-Rust/main/docs/screenshots/commit-toolbar.png)](https://raw.githubusercontent.com/807756040706/GitCommitAuto-Rust/main/docs/screenshots/commit-toolbar.png)

<a id="zh-tw"></a>

## 繁體中文

Git Commit Auto 是為 OpenIDEA 開發的 AI 提交訊息產生與迭代標籤管理外掛程式。根據 Commit 面板中勾選的變更產生提交訊息，在同一面板中檢視唯讀內文、預覽標籤前綴，並填入 Commit 視窗。

- **依勾選的變更產生訊息**：只分析選取的檔案與程式碼片段，預設提示詞引導模型產生 Conventional Commits 格式的訊息。
- **即時串流輸出**：隨 API 回傳內容持續顯示結果，支援取消產生。
- **自訂 API 設定**：填入相容於 OpenAI Chat Completions 的 API 網址、金鑰與模型名稱，可儲存多組設定。「儲存」只儲存設定，不驗證連線；「驗證並儲存」在連線驗證成功後儲存。重複點選新增不會建立多筆空白設定。
- **全域迭代標籤**：標籤清單與選取項目在所有專案間共用。可選擇是否加上 `[標籤]` 前綴；切換標籤時更新預覽及仍由外掛程式管理的 Commit 草稿，保留手動修改。
- **三區操作面板**：分別顯示標籤、內文與含標籤的預覽。內文和預覽都可複製或填入 Commit 視窗。
- **選用自動操作**：可在開啟外掛程式面板時自動產生訊息、開啟 Commit 視窗且訊息為空時產生並填入，以及產生後自動複製。
- **語言與提示詞**：介面跟隨 OpenIDEA 的語言，尚未翻譯的文字顯示英文。提交訊息可獨立選擇中文或英文，也可使用自訂系統提示詞。
- **金鑰儲存**：API 金鑰儲存在作業系統的鑰匙圈中。產生訊息時，提示詞與勾選的變更會傳送至設定的 API 服務；連線驗證不會傳送專案內容。

使用方式：安裝外掛程式後，從面板開啟設定，新增 API 設定並驗證儲存。在 Commit 面板勾選變更，產生並檢查結果後填入提交訊息。

**「提交」按鈕以所選內文或預覽完整覆蓋 Commit 訊息，不執行 Git 提交。** Commit 中的手動修改不會回傳至外掛面板。 授予「執行 IDE 命令」權限後，會自動開啟側欄式 Commit 並聚焦訊息；獨立對話框模式或權限不可用時仍需手動開啟。實際提交與推送由你在 OpenIDEA 中完成。

目前版本適用於官方 OpenIDEA 0.1.58（外掛程式 API 1.21），無須修改主程式。設定與標籤全域共用，產生的結果依專案儲存。

<a id="en"></a>

## English

Git Commit Auto brings automatic AI commit messages and custom iteration tags to OpenIDEA for everyday development, bug fixes, project phases and different requirement iterations. Generate a message from the changes checked in Commit, read the generated body, preview a tag prefix, and fill the Commit editor from one panel.

- **Selected changes only:** Analyze checked files and hunks. The default prompt asks for Conventional Commits messages.
- **Live streaming:** Display content as the API returns it, with cancellation available during generation.
- **Custom API configurations:** Supply an OpenAI-compatible Chat Completions URL, API key and model name. Keep multiple configurations. Save stores settings without a connection test; Validate and save stores them only after the test succeeds. Repeatedly clicking Add does not create empty entries.
- **Global iteration tags:** Create tags for different workflows and iterations, such as “Maintenance”, “Hotfix” and “Order refactor 2.0”. Share the tag list and selection across projects. Optionally prepend `[tag]`; switching tags updates the preview and Commit drafts still managed by the plugin while preserving manual edits.
- **Three-part panel:** Work with tags, the message body and the tagged preview separately. Copy either message or fill it into Commit.
- **Optional automation:** Generate when the plugin panel opens, generate and fill an empty message when Commit opens, or copy the result automatically.
- **Language and prompts:** The UI follows OpenIDEA's language, with English for missing translations. Choose Chinese or English for generated messages independently, or supply a custom system prompt.
- **Credential storage:** API keys stay in the operating system keychain. Generation sends prompts and checked changes to your configured API service; connection validation sends no project content.

Getting started: install the plugin, open Settings from its panel, add an API configuration, then validate and save it. Check changes in Commit, generate a message, review it and fill the editor.

**Submit replaces the entire Commit message with the chosen body or preview; it does not run Git commit.** Native edits are never copied back into the read-only plugin panel. With Execute IDE commands permission, Submit opens the Commit tool window and focuses its message. Modal Commit or unavailable permission requires manual opening. You perform the actual commit and push in OpenIDEA.

This version targets official OpenIDEA 0.1.58, plugin API 1.21, without modifying the application. Settings and tags are global; generated results stay with their project.

### Screenshots

Click a screenshot to view the full-size image.

**Automatic generation and API settings**

Enable Generate when the panel opens or automatic Commit filling to match your workflow. Configure automatic copying, tag prefixes, API profiles and a custom prompt in the same settings panel. When Commit opens through a shortcut or menu, automatic filling only handles an empty message and preserves existing manual drafts.

[![Automatic generation, API configuration and custom prompt settings (Chinese interface)](https://raw.githubusercontent.com/807756040706/GitCommitAuto-Rust/main/docs/screenshots/settings.png)](https://raw.githubusercontent.com/807756040706/GitCommitAuto-Rust/main/docs/screenshots/settings.png)

**Custom tags for workflows and requirement iterations**

Create tags for maintenance, hotfixes, different projects or feature iterations. Tags are shared across projects. Optionally combine the selected `[tag]` prefix with the generated body, then preview, copy or fill either version into Commit. Open configuration using Settings in the top-right corner.

[![Custom iteration tags, message body and tagged preview (Chinese interface)](https://raw.githubusercontent.com/807756040706/GitCommitAuto-Rust/main/docs/screenshots/iteration-tags.png)](https://raw.githubusercontent.com/807756040706/GitCommitAuto-Rust/main/docs/screenshots/iteration-tags.png)

**Generate from the Commit toolbar**

Check the changes you want to commit, then click the Git Commit Auto icon marked by the arrow to generate a message manually. This screenshot shows the button location; generation requires checked changes.

[![Git Commit Auto generation button in the Commit message toolbar (Chinese interface)](https://raw.githubusercontent.com/807756040706/GitCommitAuto-Rust/main/docs/screenshots/commit-toolbar.png)](https://raw.githubusercontent.com/807756040706/GitCommitAuto-Rust/main/docs/screenshots/commit-toolbar.png)

<a id="ko"></a>

## 한국어

Git Commit Auto는 OpenIDEA에서 AI 커밋 메시지 생성과 이터레이션 태그 관리를 지원하는 플러그인입니다. Commit 패널에서 선택한 변경 사항으로 메시지를 생성하고, 같은 패널에서 읽기 전용 본문 확인, 태그 접두사 미리 보기, Commit 편집기 입력까지 할 수 있습니다.

- **선택한 변경 사항만 분석:** 체크한 파일과 코드 변경 구간만 분석합니다. 기본 프롬프트는 Conventional Commits 형식의 메시지를 요청합니다.
- **실시간 스트리밍:** API가 반환하는 내용을 바로 표시하며, 생성 도중 취소할 수 있습니다.
- **사용자 지정 API 설정:** OpenAI Chat Completions 호환 API 주소, 키, 모델 이름으로 여러 설정을 관리합니다. 저장은 연결 테스트 없이 설정을 저장합니다. 검증 후 저장은 연결 테스트에 성공한 경우에만 저장합니다. 추가 버튼을 반복해서 눌러도 빈 설정이 계속 생기지 않습니다.
- **전역 이터레이션 태그:** 태그 목록과 선택 상태를 모든 프로젝트에서 공유합니다. `[태그]` 접두사 사용 여부를 선택할 수 있습니다. 태그를 바꾸면 미리 보기와 플러그인이 관리 중인 Commit 초안이 갱신되며, 직접 수정한 내용은 보존합니다.
- **세 영역 패널:** 태그, 메시지 본문, 태그가 포함된 미리 보기를 구분해 표시합니다. 본문이나 미리 보기를 복사하거나 Commit 편집기에 넣을 수 있습니다.
- **선택적 자동화:** 플러그인 패널을 열 때 자동 생성, Commit 창을 열 때 빈 메시지에 생성 결과 입력, 생성 후 자동 복사를 설정할 수 있습니다.
- **언어와 프롬프트:** UI는 OpenIDEA의 언어를 따르며, 번역되지 않은 문구는 영어로 표시합니다. 생성 메시지는 중국어 또는 영어로 따로 설정할 수 있고, 시스템 프롬프트도 직접 지정할 수 있습니다.
- **키 저장:** API 키는 운영체제 키체인에 저장합니다. 메시지 생성 시 프롬프트와 선택한 변경 사항을 설정된 API 서비스로 전송합니다. 연결 검증에는 프로젝트 내용을 보내지 않습니다.

사용 방법: 설치 후 패널에서 설정을 열고 API 설정을 추가한 뒤 검증하여 저장합니다. Commit에서 변경 사항을 선택하고 메시지를 생성한 다음, 내용을 확인하고 편집기에 넣으세요.

**제출 버튼은 선택한 본문이나 미리 보기로 Commit 메시지 전체를 덮어씁니다.** Commit에서 직접 수정한 내용은 읽기 전용 플러그인 패널로 복사되지 않습니다. IDE 명령 실행 권한이 있으면 Commit 도구 창을 열고 메시지에 초점을 맞춥니다. 모달 Commit 또는 권한이 없는 경우 직접 여세요. 실제 커밋과 푸시는 OpenIDEA에서 사용자가 수행합니다.

공식 OpenIDEA 0.1.58과 플러그인 API 1.21을 대상으로 하며, 앱 수정이 필요하지 않습니다. 설정과 태그는 전역으로 공유하고 생성 결과는 프로젝트별로 보관합니다.

<a id="fr"></a>

## Français

Git Commit Auto génère des messages de commit avec l'IA et gère les étiquettes d'itération dans OpenIDEA. À partir des modifications cochées dans Commit, générez un message, consultez son texte en lecture seule, prévisualisez son préfixe et insérez-le dans l'éditeur depuis un même panneau.

- **Modifications sélectionnées uniquement :** seuls les fichiers et blocs de modifications cochés sont analysés. Le prompt par défaut demande des messages au format Conventional Commits.
- **Affichage en continu :** le texte s'affiche à mesure que l'API le renvoie. Vous pouvez annuler la génération.
- **Configurations API personnalisées :** renseignez une URL compatible avec OpenAI Chat Completions, une clé API et un modèle. Conservez plusieurs configurations. Enregistrer sauvegarde sans tester la connexion ; Valider et enregistrer sauvegarde uniquement si le test réussit. Cliquer plusieurs fois sur Ajouter ne crée pas d'entrées vides.
- **Étiquettes d'itération globales :** la liste et la sélection sont partagées entre les projets. Le préfixe `[étiquette]` est facultatif. Un changement d'étiquette actualise l'aperçu et les brouillons Commit encore gérés par le plugin, tout en préservant les modifications manuelles.
- **Panneau en trois parties :** étiquettes, texte du message et aperçu avec préfixe. Copiez le texte ou l'aperçu, ou insérez-le dans Commit.
- **Automatisation facultative :** génération à l'ouverture du panneau, génération et insertion si le message est vide à l'ouverture de Commit, ou copie automatique du résultat.
- **Langue et prompts :** l'interface suit la langue d'OpenIDEA ; les textes non traduits restent en anglais. Choisissez séparément le chinois ou l'anglais pour les messages, ou définissez un prompt système personnalisé.
- **Stockage des clés :** les clés API sont conservées dans le trousseau du système. La génération envoie les prompts et les modifications cochées au service API configuré. La validation de connexion n'envoie aucun contenu du projet.

Pour commencer, installez le plugin, ouvrez ses paramètres, ajoutez une configuration API, puis validez-la et enregistrez-la. Cochez les modifications dans Commit, générez un message, relisez-le et insérez-le dans l'éditeur.

**Le bouton de soumission remplace tout le message Commit par le texte ou l’aperçu choisi.** Les modifications dans Commit ne sont jamais recopiées dans le panneau en lecture seule. Avec l’autorisation d’exécuter les commandes IDE, le bouton ouvre la fenêtre d’outils Commit et cible le message. En mode modal ou sans cette autorisation, ouvrez Commit manuellement. Vous effectuez vous-même le commit et le push dans OpenIDEA.

Cette version cible OpenIDEA officiel 0.1.58 et l'API de plugins 1.21, sans modification de l'application. Les paramètres et les étiquettes sont globaux ; les résultats restent propres à chaque projet.

<a id="pl"></a>

## Polski

Git Commit Auto generuje wiadomości commitów za pomocą AI i zarządza etykietami iteracji w OpenIDEA. Na podstawie zmian zaznaczonych w Commit możesz wygenerować wiadomość, odczytać jej treść, sprawdzić podgląd z prefiksem i wstawić ją do edytora.

- **Tylko zaznaczone zmiany:** analizowane są wybrane pliki i fragmenty zmian. Domyślny prompt prosi o wiadomości w formacie Conventional Commits.
- **Strumieniowanie na żywo:** tekst pojawia się w miarę otrzymywania odpowiedzi z API. Generowanie można anulować.
- **Własne konfiguracje API:** podaj adres zgodny z OpenAI Chat Completions, klucz API i nazwę modelu. Możesz przechowywać wiele konfiguracji. Zapisz zapisuje bez testu połączenia; Sprawdź i zapisz zapisuje dopiero po pomyślnym teście. Wielokrotne kliknięcie dodawania nie tworzy pustych wpisów.
- **Globalne etykiety iteracji:** lista i wybór etykiety są wspólne dla wszystkich projektów. Prefiks `[etykieta]` jest opcjonalny. Zmiana etykiety aktualizuje podgląd i szkice Commit nadal zarządzane przez wtyczkę, zachowując ręczne poprawki.
- **Panel z trzema obszarami:** etykiety, treść wiadomości i podgląd z etykietą. Treść lub podgląd można skopiować albo wstawić do Commit.
- **Opcjonalna automatyzacja:** generowanie przy otwarciu panelu wtyczki, generowanie i uzupełnianie pustej wiadomości przy otwarciu Commit oraz automatyczne kopiowanie wyniku.
- **Język i prompty:** interfejs używa języka OpenIDEA, a brakujące tłumaczenia są wyświetlane po angielsku. Język wiadomości można osobno ustawić na chiński lub angielski. Obsługiwany jest też własny prompt systemowy.
- **Przechowywanie kluczy:** klucze API trafiają do systemowego magazynu kluczy. Generowanie wysyła prompty i zaznaczone zmiany do skonfigurowanej usługi API. Test połączenia nie wysyła zawartości projektu.

Pierwsze kroki: zainstaluj wtyczkę, otwórz jej ustawienia, dodaj konfigurację API, zweryfikuj ją i zapisz. Zaznacz zmiany w Commit, wygeneruj wiadomość, sprawdź ją i wstaw do edytora.

**Przycisk zatwierdzania zastępuje całą wiadomość Commit wybraną treścią lub podglądem.** Ręczne zmiany w Commit nie są kopiowane do panelu tylko do odczytu. Z uprawnieniem do wykonywania poleceń IDE przycisk otwiera okno narzędzi Commit i ustawia fokus na wiadomości. W trybie modalnym lub bez uprawnienia otwórz Commit ręcznie. Właściwy commit i push wykonujesz samodzielnie w OpenIDEA.

Ta wersja jest przeznaczona dla oficjalnego OpenIDEA 0.1.58 i API wtyczek 1.21, bez modyfikowania aplikacji. Ustawienia i etykiety są globalne, a wyniki pozostają przypisane do projektu.

<a id="pt-br"></a>

## Português

Git Commit Auto gera mensagens de commit com IA e gerencia etiquetas de iteração no OpenIDEA. A partir das alterações marcadas em Commit, gere uma mensagem, leia o texto somente para leitura, confira o prefixo na prévia e preencha o editor, tudo no mesmo painel.

- **Somente alterações selecionadas:** analisa apenas os arquivos e trechos de alterações marcados. O prompt padrão solicita mensagens no formato Conventional Commits.
- **Resposta em tempo real:** o texto aparece conforme a API o retorna. É possível cancelar a geração.
- **Configurações de API personalizadas:** informe uma URL compatível com OpenAI Chat Completions, uma chave de API e o modelo. Salve várias configurações. Salvar grava sem testar a conexão; Validar e salvar grava somente após um teste bem-sucedido. Clicar repetidamente em adicionar não cria entradas vazias.
- **Etiquetas de iteração globais:** a lista e a seleção são compartilhadas entre projetos. O prefixo `[etiqueta]` é opcional. Trocar a etiqueta atualiza a prévia e os rascunhos de Commit ainda gerenciados pelo plugin, preservando as edições manuais.
- **Painel em três partes:** etiquetas, texto da mensagem e prévia com etiqueta. Copie o texto ou a prévia, ou insira o conteúdo em Commit.
- **Automação opcional:** gere ao abrir o painel do plugin, gere e preencha uma mensagem vazia ao abrir Commit ou copie o resultado automaticamente.
- **Idioma e prompts:** a interface segue o idioma do OpenIDEA; textos sem tradução aparecem em inglês. Escolha chinês ou inglês separadamente para as mensagens ou use um prompt de sistema personalizado.
- **Armazenamento de chaves:** as chaves de API ficam no gerenciador de credenciais do sistema. A geração envia os prompts e as alterações marcadas ao serviço de API configurado. A validação da conexão não envia conteúdo do projeto.

Para começar, instale o plugin, abra suas configurações, adicione uma configuração de API, valide e salve. Marque as alterações em Commit, gere a mensagem, revise e preencha o editor.

**O botão de envio substitui toda a mensagem do Commit pelo texto ou pela prévia escolhida.** Edições no Commit não são copiadas para o painel somente para leitura. Com permissão para executar comandos da IDE, o botão abre a janela de ferramentas Commit e foca a mensagem. No modo modal ou sem permissão, abra Commit manualmente. O commit e o push são executados por você no OpenIDEA.

Esta versão foi desenvolvida para o OpenIDEA oficial 0.1.58 e a API de plugins 1.21, sem modificar o aplicativo. Configurações e etiquetas são globais; os resultados ficam vinculados a cada projeto.

<a id="es"></a>

## Español

Git Commit Auto genera mensajes de commit con IA y administra etiquetas de iteración en OpenIDEA. A partir de los cambios marcados en Commit, genera un mensaje, consulta su texto de solo lectura, revisa el prefijo en la vista previa e insértalo en el editor desde un mismo panel.

- **Solo cambios seleccionados:** analiza únicamente los archivos y fragmentos de cambios marcados. El prompt predeterminado solicita mensajes con formato Conventional Commits.
- **Respuesta en tiempo real:** el texto aparece conforme lo devuelve la API. Puedes cancelar la generación.
- **Configuraciones de API personalizadas:** indica una URL compatible con OpenAI Chat Completions, una clave de API y el modelo. Guarda varias configuraciones. Guardar almacena sin probar la conexión; Validar y guardar almacena solo si la prueba tiene éxito. Pulsar varias veces el botón para agregar no crea entradas vacías.
- **Etiquetas de iteración globales:** la lista y la selección se comparten entre proyectos. El prefijo `[etiqueta]` es opcional. Cambiar la etiqueta actualiza la vista previa y los borradores de Commit que aún administra el plugin, respetando las ediciones manuales.
- **Panel de tres áreas:** etiquetas, texto del mensaje y vista previa con etiqueta. Copia el texto o la vista previa, o insértalo en Commit.
- **Automatización opcional:** genera al abrir el panel del plugin, genera y completa un mensaje vacío al abrir Commit o copia el resultado automáticamente.
- **Idioma y prompts:** la interfaz sigue el idioma de OpenIDEA; los textos sin traducir aparecen en inglés. Elige chino o inglés de forma independiente para los mensajes o utiliza un prompt de sistema personalizado.
- **Almacenamiento de claves:** las claves de API se guardan en el almacén de credenciales del sistema. La generación envía los prompts y los cambios marcados al servicio de API configurado. La validación de la conexión no envía contenido del proyecto.

Para empezar, instala el plugin, abre su configuración, agrega una configuración de API, valídala y guárdala. Marca los cambios en Commit, genera el mensaje, revísalo e insértalo en el editor.

**El botón de envío sustituye todo el mensaje de Commit por el texto o la vista previa elegidos.** Las ediciones en Commit no se copian al panel de solo lectura. Con permiso para ejecutar comandos del IDE, el botón abre la ventana de herramientas Commit y enfoca el mensaje. En modo modal o sin permiso, abre Commit manualmente. Tú realizas el commit y el push en OpenIDEA.

Esta versión está diseñada para OpenIDEA oficial 0.1.58 y la API de plugins 1.21, sin modificar la aplicación. La configuración y las etiquetas son globales; los resultados se guardan por proyecto.

<a id="tr"></a>

## Türkçe

Git Commit Auto, OpenIDEA için yapay zekâ ile commit mesajı oluşturma ve iterasyon etiketi yönetimi sunar. Commit panelinde işaretlenen değişikliklerden mesaj oluşturabilir, salt okunur metni inceleyebilir, etiket önekini önizleyebilir ve aynı panelden Commit düzenleyicisine aktarabilirsiniz.

- **Yalnızca seçili değişiklikler:** sadece işaretlenen dosyalar ve değişiklik blokları analiz edilir. Varsayılan istem, Conventional Commits biçiminde mesaj ister.
- **Canlı akış:** API yanıtı geldikçe metin görüntülenir. Mesaj oluşturmayı iptal edebilirsiniz.
- **Özel API yapılandırmaları:** OpenAI Chat Completions uyumlu bir URL, API anahtarı ve model adı girin. Birden fazla yapılandırma saklayabilirsiniz. Kaydet, bağlantıyı test etmeden kaydeder; Doğrula ve kaydet yalnızca bağlantı testi başarılı olduğunda kaydeder. Ekle düğmesine tekrar tekrar basmak boş kayıtlar oluşturmaz.
- **Genel iterasyon etiketleri:** etiket listesi ve seçimi tüm projelerde paylaşılır. `[etiket]` öneki isteğe bağlıdır. Etiketi değiştirmek önizlemeyi ve hâlâ eklenti tarafından yönetilen Commit taslaklarını günceller; elle yapılan düzenlemeler korunur.
- **Üç bölümlü panel:** etiketler, mesaj metni ve etiketli önizleme ayrı gösterilir. Metni veya önizlemeyi kopyalayabilir ya da Commit düzenleyicisine aktarabilirsiniz.
- **İsteğe bağlı otomasyon:** eklenti paneli açıldığında mesaj oluşturma, Commit açıldığında boş mesajı oluşturup doldurma veya sonucu otomatik kopyalama seçenekleri bulunur.
- **Dil ve istemler:** arayüz OpenIDEA'nın dilini izler; çevrilmemiş metinler İngilizce gösterilir. Mesajların dili ayrıca Çince veya İngilizce olarak seçilebilir. Özel sistem istemi de kullanabilirsiniz.
- **Anahtar saklama:** API anahtarları işletim sisteminin anahtar zincirinde tutulur. Mesaj oluşturulurken istemler ve işaretlenen değişiklikler yapılandırdığınız API hizmetine gönderilir. Bağlantı doğrulaması proje içeriği göndermez.

Başlamak için eklentiyi yükleyin, panelden ayarları açın, bir API yapılandırması ekleyip doğrulayarak kaydedin. Commit'te değişiklikleri işaretleyin, mesajı oluşturup inceleyin ve düzenleyiciye aktarın.

**Gönder düğmesi, Commit mesajının tamamını seçilen metin veya önizlemeyle değiştirir.** Commit içinde yapılan düzenlemeler salt okunur eklenti paneline kopyalanmaz. IDE komutlarını yürütme izniyle düğme Commit araç penceresini açar ve mesaja odaklanır. Modal modda veya izin yoksa Commit’i elle açın. Asıl commit ve push işlemlerini OpenIDEA'da siz yaparsınız.

Bu sürüm, uygulamada değişiklik yapmadan resmî OpenIDEA 0.1.58 ve eklenti API 1.21 ile çalışmak üzere hazırlanmıştır. Ayarlar ve etiketler geneldir; oluşturulan sonuçlar projeye özeldir.

<a id="ru"></a>

## Русский

Git Commit Auto создаёт сообщения коммитов с помощью ИИ и управляет метками итераций в OpenIDEA. На основе изменений, отмеченных в Commit, можно создать сообщение, прочитать текст без редактирования, проверить префикс в предпросмотре и вставить результат в редактор из одной панели.

- **Только выбранные изменения:** анализируются лишь отмеченные файлы и фрагменты изменений. Стандартный промпт запрашивает сообщения в формате Conventional Commits.
- **Потоковый вывод:** текст отображается по мере поступления ответа от API. Генерацию можно отменить.
- **Свои конфигурации API:** укажите URL, совместимый с OpenAI Chat Completions, ключ API и имя модели. Можно хранить несколько конфигураций. Сохранить записывает настройки без проверки соединения; Проверить и сохранить записывает их только после успешной проверки. Повторное нажатие кнопки добавления не создаёт пустых записей.
- **Общие метки итераций:** список меток и выбранная метка синхронизируются между проектами. Префикс `[метка]` необязателен. Смена метки обновляет предпросмотр и черновики Commit, которыми ещё управляет плагин, сохраняя ручные правки.
- **Панель из трёх частей:** метки, текст сообщения и предпросмотр с меткой. Текст или предпросмотр можно скопировать либо вставить в Commit.
- **Автоматизация по желанию:** генерация при открытии панели плагина, генерация и заполнение пустого сообщения при открытии Commit, а также автоматическое копирование результата.
- **Язык и промпты:** интерфейс использует язык OpenIDEA; непереведённые строки отображаются на английском. Для сообщений можно отдельно выбрать китайский или английский язык, а также задать свой системный промпт.
- **Хранение ключей:** ключи API сохраняются в системном хранилище учётных данных. При генерации промпты и отмеченные изменения отправляются настроенному API-сервису. Проверка соединения не отправляет содержимое проекта.

Начало работы: установите плагин, откройте его настройки, добавьте конфигурацию API, проверьте и сохраните её. Отметьте изменения в Commit, создайте сообщение, проверьте его и вставьте в редактор.

**Кнопка отправки полностью заменяет сообщение Commit выбранным текстом или предпросмотром.** Правки в Commit не копируются обратно в панель плагина, доступную только для чтения. Если Commit скрыт, откройте его вручную. Сам коммит и отправку изменений вы выполняете в OpenIDEA.

Эта версия рассчитана на официальный OpenIDEA 0.1.58 и API плагинов 1.21, без изменения приложения. Настройки и метки общие для всех проектов, а результаты сохраняются отдельно для каждого проекта.
