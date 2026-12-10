use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

pub const KEYCHAIN_SERVICE: &str = "sortwise";
pub const KEYCHAIN_ACCOUNT: &str = "ai_provider_api_key";
const MAX_PROMPT_CHARS: usize = 6_500;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderConfigRecord {
    #[serde(default)]
    pub id: i64,
    #[serde(default)]
    pub name: String,
    pub preset: String,
    pub base_url: String,
    pub model_name: String,
    pub timeout_secs: i64,
    pub max_concurrency: i64,
    pub enabled: bool,
    pub has_api_key: bool,
}

impl Default for ProviderConfigRecord {
    fn default() -> Self {
        Self {
            id: 0,
            name: "DeepSeek".to_string(),
            preset: "deepseek".to_string(),
            base_url: "https://api.deepseek.com/v1".to_string(),
            model_name: "deepseek-chat".to_string(),
            timeout_secs: 30,
            max_concurrency: 3,
            enabled: false,
            has_api_key: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProvidersOverviewDto {
    pub ai_enabled: bool,
    pub providers: Vec<ProviderConfigRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileAnalysisResult {
    pub description: String,
    pub category: String,
    pub project_or_subject: Option<String>,
    pub document_type: Option<String>,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueryExpansionResult {
    pub keywords: Vec<String>,
    pub inferred_extension: Option<String>,
    pub inferred_category: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RerankCandidate {
    pub file_id: i64,
    pub filename: String,
    pub path: String,
    pub category: Option<String>,
    pub description: Option<String>,
    pub excerpt: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RerankedHit {
    pub file_id: i64,
    pub score: f64,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrgPlanFileInput {
    pub file_id: i64,
    pub filename: String,
    pub relative_path: String,
    pub extension: String,
    pub category: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrgPlanProposal {
    pub file_id: i64,
    pub relative_target_path: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrgPlanOverview {
    pub run_label: String,
    #[serde(default)]
    pub target_folders: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrgRefineItemInput {
    pub suggestion_id: i64,
    pub filename: String,
    pub current_relative_target: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrgRefineDecision {
    pub suggestion_id: i64,
    /// "update" | "remove"
    pub action: String,
    #[serde(default)]
    pub relative_target_path: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenameFileInput {
    pub file_id: i64,
    pub filename: String,
    pub extension: String,
    pub relative_path: String,
    pub content_excerpt: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenameProposal {
    pub file_id: i64,
    pub new_filename: String,
    #[serde(default)]
    pub reason: String,
}

/// Abstracts OS Keychain access so unit tests can run without touching Windows Credential Manager.
pub trait SecretStore: Send + Sync {
    fn set_api_key(&self, key: &str) -> AppResult<()>;
    fn get_api_key(&self) -> AppResult<Option<String>>;
    fn delete_api_key(&self) -> AppResult<()>;

    fn set_provider_key(&self, _provider_id: i64, key: &str) -> AppResult<()> {
        self.set_api_key(key)
    }
    fn get_provider_key(&self, _provider_id: i64) -> AppResult<Option<String>> {
        self.get_api_key()
    }
    fn delete_provider_key(&self, _provider_id: i64) -> AppResult<()> {
        self.delete_api_key()
    }
}

#[derive(Default, Clone)]
pub struct OsKeychainStore;

impl OsKeychainStore {
    fn account_for(provider_id: i64) -> String {
        format!("ai_provider_key_{provider_id}")
    }
}

impl SecretStore for OsKeychainStore {
    fn set_api_key(&self, key: &str) -> AppResult<()> {
        let entry = keyring::Entry::new(KEYCHAIN_SERVICE, KEYCHAIN_ACCOUNT)
            .map_err(|e| AppError::Internal(format!("Keychain init failed: {e}")))?;
        entry
            .set_password(key)
            .map_err(|e| AppError::Internal(format!("Keychain save failed: {e}")))?;
        Ok(())
    }

    fn get_api_key(&self) -> AppResult<Option<String>> {
        let entry = keyring::Entry::new(KEYCHAIN_SERVICE, KEYCHAIN_ACCOUNT)
            .map_err(|e| AppError::Internal(format!("Keychain init failed: {e}")))?;
        match entry.get_password() {
            Ok(pw) if !pw.trim().is_empty() => Ok(Some(pw)),
            Ok(_) => Ok(None),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(AppError::Internal(format!("Keychain read failed: {e}"))),
        }
    }

    fn delete_api_key(&self) -> AppResult<()> {
        let entry = keyring::Entry::new(KEYCHAIN_SERVICE, KEYCHAIN_ACCOUNT)
            .map_err(|e| AppError::Internal(format!("Keychain init failed: {e}")))?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(AppError::Internal(format!("Keychain delete failed: {e}"))),
        }
    }

    fn set_provider_key(&self, provider_id: i64, key: &str) -> AppResult<()> {
        let account = Self::account_for(provider_id);
        let entry = keyring::Entry::new(KEYCHAIN_SERVICE, &account)
            .map_err(|e| AppError::Internal(format!("Keychain init failed: {e}")))?;
        entry
            .set_password(key)
            .map_err(|e| AppError::Internal(format!("Keychain save failed: {e}")))?;
        Ok(())
    }

    fn get_provider_key(&self, provider_id: i64) -> AppResult<Option<String>> {
        let account = Self::account_for(provider_id);
        let entry = keyring::Entry::new(KEYCHAIN_SERVICE, &account)
            .map_err(|e| AppError::Internal(format!("Keychain init failed: {e}")))?;
        match entry.get_password() {
            Ok(pw) if !pw.trim().is_empty() => Ok(Some(pw)),
            Ok(_) | Err(keyring::Error::NoEntry) => self.get_api_key(),
            Err(e) => Err(AppError::Internal(format!("Keychain read failed: {e}"))),
        }
    }

    fn delete_provider_key(&self, provider_id: i64) -> AppResult<()> {
        let account = Self::account_for(provider_id);
        let entry = keyring::Entry::new(KEYCHAIN_SERVICE, &account)
            .map_err(|e| AppError::Internal(format!("Keychain init failed: {e}")))?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(AppError::Internal(format!("Keychain delete failed: {e}"))),
        }
    }
}

/// Trait implemented by the live OpenAI-compatible HTTP client and deterministic test mocks.
pub trait LlmProvider: Send + Sync {
    fn analyze_file(
        &self,
        filename: &str,
        extension: &str,
        content_sample: &str,
        categories: &[String],
    ) -> AppResult<FileAnalysisResult>;

    fn expand_query(
        &self,
        user_query: &str,
        categories: &[String],
    ) -> AppResult<QueryExpansionResult>;

    fn rerank_candidates(
        &self,
        user_query: &str,
        candidates: &[RerankCandidate],
    ) -> AppResult<Vec<RerankedHit>>;

    fn plan_folder_organization(
        &self,
        instruction: &str,
        files: &[OrgPlanFileInput],
    ) -> AppResult<Vec<OrgPlanProposal>>;

    fn plan_folder_overview(
        &self,
        instruction: &str,
        _sample_filenames: &[String],
        _existing_subfolders: &[String],
        _aliases: &[(String, String)],
    ) -> AppResult<OrgPlanOverview> {
        let trimmed = instruction.trim();
        let fallback = if trimmed.chars().count() > 64 {
            format!("{}…", trimmed.chars().take(63).collect::<String>())
        } else if trimmed.is_empty() {
            "Organized files by AI plan".to_string()
        } else {
            trimmed.to_string()
        };
        Ok(OrgPlanOverview {
            run_label: fallback,
            target_folders: Vec::new(),
        })
    }

    fn plan_folder_organization_with_taxonomy(
        &self,
        instruction: &str,
        _target_folders: &[String],
        _aliases: &[(String, String)],
        files: &[OrgPlanFileInput],
    ) -> AppResult<Vec<OrgPlanProposal>> {
        self.plan_folder_organization(instruction, files)
    }

    fn refine_organization_plan(
        &self,
        _refinement_instruction: &str,
        _existing_proposed_folders: &[String],
        _items: &[OrgRefineItemInput],
    ) -> AppResult<Vec<OrgRefineDecision>> {
        Ok(Vec::new())
    }

    fn plan_batch_rename(
        &self,
        _instruction: &str,
        _files: &[RenameFileInput],
    ) -> AppResult<Vec<RenameProposal>> {
        Ok(Vec::new())
    }

    fn summarize_run_label(
        &self,
        instruction: &str,
        _sample_destinations: &[String],
    ) -> AppResult<String> {
        Ok(instruction.trim().chars().take(60).collect())
    }

    fn test_connection(&self) -> AppResult<String>;
}

pub struct OpenAiCompatibleClient {
    config: ProviderConfigRecord,
    api_key: Option<String>,
    http: reqwest::Client,
}

#[derive(Serialize)]
struct ChatRequest<'a> {
    model: &'a str,
    temperature: f32,
    messages: Vec<ChatMessage<'a>>,
}

#[derive(Serialize)]
struct ChatMessage<'a> {
    role: &'a str,
    content: &'a str,
}

#[derive(Deserialize)]
struct ChatResponse {
    choices: Vec<ChatChoice>,
}

#[derive(Deserialize)]
struct ChatChoice {
    message: ChatResponseMessage,
}

#[derive(Deserialize)]
struct ChatResponseMessage {
    content: Option<String>,
}

impl OpenAiCompatibleClient {
    pub fn new(config: ProviderConfigRecord, api_key: Option<String>) -> AppResult<Self> {
        let timeout = Duration::from_secs(config.timeout_secs.clamp(5, 180) as u64);
        let http = reqwest::Client::builder()
            .timeout(timeout)
            .build()
            .map_err(|e| AppError::Internal(format!("Failed to build HTTP client: {e}")))?;
        Ok(Self {
            config,
            api_key,
            http,
        })
    }

    fn chat_completion_sync(&self, system_prompt: &str, user_prompt: &str) -> AppResult<String> {
        let endpoint = format!(
            "{}/chat/completions",
            self.config.base_url.trim_end_matches('/')
        );
        let model = self.config.model_name.clone();
        let api_key = self.api_key.clone();
        let http = self.http.clone();
        let sys = system_prompt.to_string();
        let usr = user_prompt.to_string();

        let fut = async move {
            let mut last_err = String::new();
            for attempt in 0..3u32 {
                let mut req = http.post(&endpoint).json(&ChatRequest {
                    model: &model,
                    temperature: 0.1,
                    messages: vec![
                        ChatMessage {
                            role: "system",
                            content: &sys,
                        },
                        ChatMessage {
                            role: "user",
                            content: &usr,
                        },
                    ],
                });

                if let Some(ref key) = api_key {
                    if !key.trim().is_empty() {
                        req = req.bearer_auth(key.trim());
                    }
                }

                match req.send().await {
                    Ok(resp) => {
                        let status = resp.status();
                        if status.is_success() {
                            let parsed: ChatResponse = resp.json().await.map_err(|e| {
                                AppError::Internal(format!("Invalid LLM JSON response: {e}"))
                            })?;
                            let content = parsed
                                .choices
                                .into_iter()
                                .next()
                                .and_then(|c| c.message.content)
                                .unwrap_or_default();
                            return Ok(content);
                        }
                        let body = resp.text().await.unwrap_or_default();
                        last_err = format!("HTTP {status}: {}", body.chars().take(240).collect::<String>());
                        if status.as_u16() == 429 || status.is_server_error() {
                            tokio::time::sleep(Duration::from_millis(400 * 2u64.pow(attempt))).await;
                            continue;
                        }
                        return Err(AppError::Internal(last_err));
                    }
                    Err(e) => {
                        last_err = format!("LLM request failed: {e}");
                        tokio::time::sleep(Duration::from_millis(400 * 2u64.pow(attempt))).await;
                    }
                }
            }
            Err(AppError::Internal(last_err))
        };

        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.block_on(fut)
        } else {
            let rt = tokio::runtime::Runtime::new()
                .map_err(|e| AppError::Internal(format!("Tokio runtime error: {e}")))?;
            rt.block_on(fut)
        }
    }
}

/// Extracts the outermost JSON object or array from an LLM response, cleanly stripping
/// `<think>...</think>` reasoning blocks, markdown code fences, and surrounding prose.
pub fn strip_json_fences(raw: &str) -> &str {
    // Drop leading <think>...</think> reasoning block if present (DeepSeek/Qwen reasoning models)
    let without_think = if let Some(start) = raw.find("<think>") {
        if let Some(end) = raw[start..].find("</think>") {
            &raw[start + end + "</think>".len()..]
        } else {
            raw
        }
    } else {
        raw
    };

    let trimmed = without_think.trim();
    let unfenced = if let Some(rest) = trimmed.strip_prefix("```json") {
        rest.trim().strip_suffix("```").unwrap_or(rest).trim()
    } else if let Some(rest) = trimmed.strip_prefix("```") {
        rest.trim().strip_suffix("```").unwrap_or(rest).trim()
    } else {
        trimmed
    };

    // Locate the outermost JSON object `{...}` or array `[...]` if surrounded by prose
    let first_obj = unfenced.find('{');
    let first_arr = unfenced.find('[');
    match (first_obj, first_arr) {
        (Some(o), Some(a)) if a < o => {
            if let Some(last_a) = unfenced.rfind(']') {
                if last_a >= a {
                    return unfenced[a..=last_a].trim();
                }
            }
        }
        (Some(o), _) => {
            if let Some(last_o) = unfenced.rfind('}') {
                if last_o >= o {
                    return unfenced[o..=last_o].trim();
                }
            }
        }
        (None, Some(a)) => {
            if let Some(last_a) = unfenced.rfind(']') {
                if last_a >= a {
                    return unfenced[a..=last_a].trim();
                }
            }
        }
        (None, None) => {}
    }

    unfenced
}

/// Discovers locally available models from an OpenAI-compatible local runtime (Ollama or LM Studio)
/// by querying `{base_url}/models` with a short timeout.
pub fn discover_local_models(base_url: &str) -> AppResult<Vec<String>> {
    let base = base_url.trim().trim_end_matches('/');
    if base.is_empty() {
        return Ok(Vec::new());
    }
    let endpoint = format!("{base}/models");
    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(4))
        .build()
        .map_err(|e| AppError::Internal(format!("Failed to build HTTP client: {e}")))?;

    let fut = async move {
        let resp = http
            .get(&endpoint)
            .send()
            .await
            .map_err(|e| AppError::Internal(format!("Could not reach local server at {endpoint}: {e}")))?;
        if !resp.status().is_success() {
            return Err(AppError::Internal(format!(
                "Local server returned HTTP {}",
                resp.status()
            )));
        }
        let val: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| AppError::Internal(format!("Invalid model list JSON: {e}")))?;
        let mut names = Vec::new();
        if let Some(arr) = val.get("data").and_then(|d| d.as_array()) {
            for item in arr {
                if let Some(id) = item.get("id").and_then(|v| v.as_str()) {
                    if !id.trim().is_empty() {
                        names.push(id.trim().to_string());
                    }
                }
            }
        } else if let Some(arr) = val.get("models").and_then(|d| d.as_array()) {
            for item in arr {
                if let Some(name) = item.get("name").and_then(|v| v.as_str()) {
                    if !name.trim().is_empty() {
                        names.push(name.trim().to_string());
                    }
                }
            }
        }
        names.sort();
        names.dedup();
        Ok(names)
    };

    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        handle.block_on(fut)
    } else {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| AppError::Internal(format!("Tokio runtime error: {e}")))?;
        rt.block_on(fut)
    }
}

pub fn truncate_for_prompt(text: &str) -> String {
    text.chars().take(MAX_PROMPT_CHARS).collect()
}

impl LlmProvider for OpenAiCompatibleClient {
    fn analyze_file(
        &self,
        filename: &str,
        extension: &str,
        content_sample: &str,
        categories: &[String],
    ) -> AppResult<FileAnalysisResult> {
        let sample = truncate_for_prompt(content_sample);
        if sample.trim().len() < 12 {
            return Ok(FileAnalysisResult {
                description: "Insufficient extracted text to summarize reliably.".to_string(),
                category: "Unknown".to_string(),
                project_or_subject: None,
                document_type: None,
                tags: vec![],
            });
        }

        let cats_list = categories.join(", ");
        let system = format!(
            "You analyze local user files strictly from provided text. Return ONLY valid JSON with keys: \
             description (1-2 grounded sentences), category (must be one of: {cats_list}; use \"Unknown\" if content is insufficient or ambiguous), \
             project_or_subject (string or null), document_type (string or null), tags (array of 1-5 short lowercase strings). \
             Never invent facts not present in the text."
        );
        let user = format!(
            "Filename: {filename}\nExtension: {extension}\nExtracted content:\n{sample}"
        );

        let raw = self.chat_completion_sync(&system, &user)?;
        let cleaned = strip_json_fences(&raw);
        let mut parsed: FileAnalysisResult = serde_json::from_str(cleaned)
            .map_err(|e| AppError::Internal(format!("Failed to parse analysis JSON: {e}")))?;

        // Enforce valid category or fallback to Unknown
        if !categories.iter().any(|c| c.eq_ignore_ascii_case(&parsed.category)) {
            parsed.category = "Unknown".to_string();
        }
        parsed.tags = parsed
            .tags
            .into_iter()
            .map(|t| t.trim().to_lowercase())
            .filter(|t| !t.is_empty())
            .take(6)
            .collect();

        Ok(parsed)
    }

    fn expand_query(
        &self,
        user_query: &str,
        categories: &[String],
    ) -> AppResult<QueryExpansionResult> {
        let cats_list = categories.join(", ");
        let system = format!(
            "Convert a user's natural-language file search into JSON with keys: \
             keywords (array of 2-8 concise search terms or synonyms found in matching documents), \
             inferred_extension (lowercase extension like \"pdf\" or null if not requested), \
             inferred_category (one of [{cats_list}] or null). Return ONLY valid JSON."
        );
        let raw = self.chat_completion_sync(&system, user_query)?;
        let cleaned = strip_json_fences(&raw);
        let parsed: QueryExpansionResult = serde_json::from_str(cleaned)
            .map_err(|e| AppError::Internal(format!("Failed to parse query expansion JSON: {e}")))?;
        Ok(parsed)
    }

    fn rerank_candidates(
        &self,
        user_query: &str,
        candidates: &[RerankCandidate],
    ) -> AppResult<Vec<RerankedHit>> {
        if candidates.is_empty() {
            return Ok(vec![]);
        }
        let payload = serde_json::to_string(candidates)?;
        let system = "You rerank local file search candidates strictly based on their actual excerpts and metadata. \
                      Return ONLY a JSON array of objects: [{\"file_id\": number, \"score\": number (0.0-1.0), \"reason\": \"one concise grounded sentence\"}]. \
                      Prioritize files whose excerpt directly discusses the query topic.";
        let user = format!("Query: {user_query}\nCandidates:\n{payload}");
        let raw = self.chat_completion_sync(system, &user)?;
        let cleaned = strip_json_fences(&raw);
        let parsed: Vec<RerankedHit> = serde_json::from_str(cleaned)
            .map_err(|e| AppError::Internal(format!("Failed to parse rerank JSON: {e}")))?;
        Ok(parsed)
    }

    fn plan_folder_overview(
        &self,
        instruction: &str,
        sample_filenames: &[String],
        existing_subfolders: &[String],
        aliases: &[(String, String)],
    ) -> AppResult<OrgPlanOverview> {
        let system = "You are preparing an organization plan for a local folder. \
                      Return ONLY valid JSON with two keys: \
                      \"run_label\" (a crisp 4-9 word past-tense title summarizing what this run does, suitable for an activity log, e.g. \"Anime and shows sorted into season folders\" or \"Novels grouped into individual title folders\" — NEVER repeat the raw prompt verbatim), \
                      \"target_folders\" (array of clean, consistent subfolder names in Title Case to reuse across batches). \
                      Honor every provided alias mapping strictly.";
        let alias_map: serde_json::Map<String, serde_json::Value> = aliases
            .iter()
            .map(|(a, c)| (a.clone(), serde_json::json!(c)))
            .collect();
        let payload = serde_json::json!({
            "instruction": instruction,
            "known_aliases": alias_map,
            "existing_subfolders": existing_subfolders,
            "sample_files": sample_filenames,
        });
        let raw = self.chat_completion_sync(system, &payload.to_string())?;
        let cleaned = strip_json_fences(&raw);
        let parsed: OrgPlanOverview = serde_json::from_str(cleaned)
            .map_err(|e| AppError::Internal(format!("Failed to parse plan overview JSON: {e}")))?;
        Ok(parsed)
    }

    fn plan_folder_organization(
        &self,
        instruction: &str,
        files: &[OrgPlanFileInput],
    ) -> AppResult<Vec<OrgPlanProposal>> {
        self.plan_folder_organization_with_taxonomy(instruction, &[], &[], files)
    }

    fn plan_folder_organization_with_taxonomy(
        &self,
        instruction: &str,
        target_folders: &[String],
        aliases: &[(String, String)],
        files: &[OrgPlanFileInput],
    ) -> AppResult<Vec<OrgPlanProposal>> {
        if files.is_empty() {
            return Ok(vec![]);
        }
        // Compact per-file representation to minimize token count & latency
        let compact: Vec<serde_json::Value> = files
            .iter()
            .map(|f| {
                let mut obj = serde_json::Map::new();
                obj.insert("id".into(), serde_json::json!(f.file_id));
                obj.insert("name".into(), serde_json::json!(f.filename));
                if f.relative_path != f.filename {
                    obj.insert("rel".into(), serde_json::json!(f.relative_path));
                }
                if let Some(ref cat) = f.category {
                    if !cat.eq_ignore_ascii_case("unknown") {
                        obj.insert("cat".into(), serde_json::json!(cat));
                    }
                }
                serde_json::Value::Object(obj)
            })
            .collect();
        let payload = serde_json::to_string(&compact)?;
        let folders_hint = if target_folders.is_empty() {
            String::new()
        } else {
            format!(
                "\nPreferred canonical folder names (reuse these exact spellings when a file belongs to them; create new ones only when needed): {}",
                serde_json::to_string(target_folders)?
            )
        };
        let alias_hint = if aliases.is_empty() {
            String::new()
        } else {
            let pairs: Vec<String> = aliases
                .iter()
                .map(|(a, c)| format!("\"{a}\" => \"{c}\""))
                .collect();
            format!(
                "\nMandatory folder alias rules (always treat the left name as the right canonical folder): {}",
                pairs.join(", ")
            )
        };
        let system = "You organize local files inside a single root folder strictly following the user's instruction. \
                      Return ONLY a JSON array of objects: [{\"file_id\": number, \"relative_target_path\": \"Subfolder/exact_filename.ext\", \"reason\": \"very short reason (max 8 words)\"}]. \
                      Rules: \
                      1. Use forward slashes in relative_target_path, relative to the root folder (never start with '/' or use '..'). \
                      2. Preserve the original filename and extension unless the user explicitly asks to rename files. \
                      3. Use clean, consistent folder names (Title Case for series/novel/show names). \
                      4. Omit files that are already in the right place or do not match the instruction.";
        let user = format!(
            "User instruction: {instruction}{folders_hint}{alias_hint}\nFiles:\n{payload}"
        );
        let raw = self.chat_completion_sync(system, &user)?;
        let cleaned = strip_json_fences(&raw);
        let parsed: Vec<OrgPlanProposal> = serde_json::from_str(cleaned)
            .map_err(|e| AppError::Internal(format!("Failed to parse organization plan JSON: {e}")))?;
        Ok(parsed)
    }

    fn plan_batch_rename(
        &self,
        instruction: &str,
        files: &[RenameFileInput],
    ) -> AppResult<Vec<RenameProposal>> {
        if files.is_empty() {
            return Ok(vec![]);
        }
        let compact: Vec<serde_json::Value> = files
            .iter()
            .map(|f| {
                let mut obj = serde_json::Map::new();
                obj.insert("id".into(), serde_json::json!(f.file_id));
                obj.insert("name".into(), serde_json::json!(f.filename));
                obj.insert("ext".into(), serde_json::json!(f.extension));
                if let Some(ref excerpt) = f.content_excerpt {
                    if !excerpt.trim().is_empty() {
                        let clipped: String = excerpt.chars().take(900).collect();
                        obj.insert("excerpt".into(), serde_json::json!(clipped));
                    }
                }
                serde_json::Value::Object(obj)
            })
            .collect();
        let payload = serde_json::to_string(&compact)?;
        let system = "You rename local files strictly following the user's naming rule and actual document excerpts. \
                      Return ONLY a JSON array of objects: [{\"file_id\": number, \"new_filename\": \"clean_name.ext\", \"reason\": \"short reason (max 8 words)\"}]. \
                      Rules: \
                      1. Always preserve the exact original file extension (e.g. .pdf, .docx, .mkv). \
                      2. Never include folder slashes (/ or \\) or invalid filename characters (< > : \" | ? *). \
                      3. Only use facts grounded in the filename or provided excerpt—never invent dates or authors. \
                      4. Omit files whose name already matches the requested format or cannot be safely renamed.";
        let user = format!("Naming rule: {instruction}\nFiles:\n{payload}");
        let raw = self.chat_completion_sync(system, &user)?;
        let cleaned = strip_json_fences(&raw);
        let parsed: Vec<RenameProposal> = serde_json::from_str(cleaned)
            .map_err(|e| AppError::Internal(format!("Failed to parse rename plan JSON: {e}")))?;
        Ok(parsed)
    }

    fn summarize_run_label(
        &self,
        instruction: &str,
        sample_destinations: &[String],
    ) -> AppResult<String> {
        let system = "Write a single crisp 4-9 word past-tense title summarizing this file organization run (e.g. \"Anime and shows sorted into season folders\" or \"Invoices renamed with date and vendor\"). \
                      Return ONLY the plain title text with no quotes, no markdown, and no trailing period.";
        let user = format!(
            "User instruction: {instruction}\nSample target folders/files: {}",
            serde_json::to_string(sample_destinations)?
        );
        let raw = self.chat_completion_sync(system, &user)?;
        let cleaned = strip_json_fences(&raw)
            .trim()
            .trim_matches('"')
            .trim_end_matches('.')
            .to_string();
        Ok(cleaned)
    }

    fn refine_organization_plan(
        &self,
        refinement_instruction: &str,
        existing_proposed_folders: &[String],
        items: &[OrgRefineItemInput],
    ) -> AppResult<Vec<OrgRefineDecision>> {
        if items.is_empty() {
            return Ok(vec![]);
        }
        let compact: Vec<serde_json::Value> = items
            .iter()
            .map(|it| {
                serde_json::json!({
                    "id": it.suggestion_id,
                    "file": it.filename,
                    "to": it.current_relative_target,
                })
            })
            .collect();
        let payload = serde_json::to_string(&compact)?;
        let folders_ctx = serde_json::to_string(existing_proposed_folders)?;
        let system = "You refine an existing file organization plan strictly following the user's modification request. \
                      The user may ask to merge folders/aliases (e.g. an abbreviation and full title are the same show), split folders apart, change folder/season naming, rename destinations, or exclude/remove specific files or categories from the plan. \
                      Return ONLY a JSON array containing ONLY the items that need to change (omit unchanged items): \
                      [{\"suggestion_id\": number, \"action\": \"update\" | \"remove\", \"relative_target_path\": \"NewFolder/exact_filename.ext\" (required when action is \"update\"), \"reason\": \"short reason (max 8 words)\"}]. \
                      Rules: \
                      1. Use forward slashes in relative_target_path, relative to the root folder (never start with '/' or use '..'). \
                      2. Preserve the exact original filename unless the user explicitly asks to rename files. \
                      3. Use action \"remove\" when the user wants a file or group excluded or left untouched. \
                      4. Return [] if no items in this batch are affected by the user's request.";
        let user = format!(
            "Modification request: {refinement_instruction}\nAll folders currently in this plan: {folders_ctx}\nBatch of planned moves:\n{payload}"
        );
        let raw = self.chat_completion_sync(system, &user)?;
        let cleaned = strip_json_fences(&raw);
        let parsed: Vec<OrgRefineDecision> = serde_json::from_str(cleaned)
            .map_err(|e| AppError::Internal(format!("Failed to parse refinement JSON: {e}")))?;
        Ok(parsed)
    }

    fn test_connection(&self) -> AppResult<String> {
        let reply = self.chat_completion_sync(
            "Reply with the single word OK.",
            "Ping",
        )?;
        Ok(reply.trim().to_string())
    }
}
