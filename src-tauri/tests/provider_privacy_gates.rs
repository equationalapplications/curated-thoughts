use std::sync::Mutex;
use tauri_app_lib::inference::config::{GenerationConfig, GenerationProviderKind};
use tauri_app_lib::inference::{
    initialize_provider_headless, update_provider_with_brain_path, GenerationProvider,
    InferenceState,
};
use tauri_app_lib::privacy::{self, PrivacyMode};
use tempfile::TempDir;

fn strict_brain() -> TempDir {
    let tmp = TempDir::new().expect("tempdir");
    privacy::write_privacy_mode(tmp.path(), PrivacyMode::Strict, true).expect("privacy mode");
    tmp
}

fn external_config() -> GenerationConfig {
    GenerationConfig {
        provider: GenerationProviderKind::External,
        model_path: None,
        model_name: Some("gpt-test".to_string()),
        external_url: Some("https://api.example.com/v1".to_string()),
        api_key: Some("sk-test".to_string()),
        timeout_secs: None,
    }
}

#[test]
fn initialize_provider_refuses_external_under_strict() {
    let tmp = strict_brain();
    let err = match initialize_provider_headless(tmp.path(), &external_config()) {
        Err(e) => e,
        Ok(_) => panic!("expected refusal under Strict"),
    };
    assert_eq!(
        err.to_string(),
        "privacy-mode-strict: external generation is disabled"
    );
}

#[test]
fn initialize_provider_builds_external_under_connected() {
    let tmp = TempDir::new().expect("tempdir");
    privacy::write_privacy_mode(tmp.path(), PrivacyMode::Connected, true).expect("privacy mode");
    let provider = initialize_provider_headless(tmp.path(), &external_config())
        .expect("external builds under Connected");
    assert!(matches!(provider, GenerationProvider::External { .. }));
}

#[test]
fn initialize_provider_fails_closed_on_corrupt_config() {
    let tmp = TempDir::new().expect("tempdir");
    std::fs::write(tmp.path().join("config.json"), "{not json").expect("corrupt config");
    // Privacy state is unresolvable → treat as Strict, refuse External.
    // Byte-exact message via the headless seam (update_provider_with_
    // brain_path would surface the load error first).
    let result = initialize_provider_headless(tmp.path(), &external_config());
    assert!(result.is_err());
    let err = match result {
        Err(e) => e,
        Ok(_) => panic!("expected fail-closed refusal"),
    };
    assert_eq!(
        err.to_string(),
        "privacy-mode-strict: external generation is disabled"
    );
}

#[test]
fn update_provider_rejects_external_under_strict_round_trip() {
    // spec §6.2: the existing save-time gate still holds after Task 2.
    let tmp = strict_brain();
    let state = InferenceState(Mutex::new(GenerationProvider::Unconfigured));
    let err = update_provider_with_brain_path(tmp.path(), external_config(), &state, None)
        .unwrap_err();
    assert!(err.contains("privacy-mode-strict"));
}
