use crate::record;

#[test]
fn gemini_and_antigravity_each_name_their_config_folder_variable() {
    let gemini = record("gemini");
    assert_eq!(gemini.config_dir_var.as_deref(), Some("GEMINI_CLI_HOME"));
    let agy = record("antigravity-acp");
    assert_eq!(agy.config_dir_var.as_deref(), Some("GEMINI_HOME"));
}
