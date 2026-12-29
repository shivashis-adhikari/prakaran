//! The Supreme Court's reporter, nkp.gov.np. It's a small government server, so callers go gently.

use std::sync::LazyLock;
use std::time::Duration;

static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(60)))
        .http_status_as_error(false)
        .build()
        .into()
});

/// The page repeats a menu and a sidebar around every decision. Keep only the decision.
fn trim(html: &str) -> Option<&str> {
    let page = &html[html.find("<h1 class=\"post-title\">")?..];
    Some(&page[..page.find("<h1 class=\"we-decore\">").unwrap_or(page.len())])
}

/// Ok(None) when the number isn't in use.
pub fn fetch(id: i64) -> Result<Option<String>, ureq::Error> {
    let mut r = AGENT.get(format!("https://nkp.gov.np/full_detail/{id}")).call()?;
    let status = r.status().as_u16();
    if status != 200 && status != 404 {
        return Err(ureq::Error::StatusCode(status));
    }
    if status == 404 {
        return Ok(None);
    }
    Ok(trim(&r.body_mut().with_config().limit(40 << 20).read_to_string()?).map(str::to_owned))
}
