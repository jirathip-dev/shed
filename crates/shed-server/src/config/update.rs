use super::var;

#[must_use]
pub fn update_source() -> (String, String) {
    let repo = "https://github.com/jirathip-dev/shed";
    let repo_var = var("SHED_UPDATE_REPO").unwrap_or_else(|| format!("{repo}.git"));
    let releases =
        var("SHED_UPDATE_RELEASES").unwrap_or_else(|| format!("{repo}/releases/download"));
    (repo_var, releases)
}
