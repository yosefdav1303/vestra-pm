//! M1-4 red test contract. The resolver is deliberately unimplemented in this test-only commit.
use crate::{App, bots::ModelRef};
use super::ai::{self, Route};
use std::sync::Mutex;
static ROUTES: Mutex<Vec<(ModelRef, Route)>> = Mutex::new(Vec::new());
pub fn test_route(to: ModelRef, base: String) {
    let route = Route { name: "Synthetic".into(), kind: "openai".into(), base, model: to.model.clone(), key: None, context_size: None };
    ROUTES.lock().unwrap().push((to, route));
}
pub fn clear_test_routes() { ROUTES.lock().unwrap().clear(); }
// Future production resolver will use this only in cfg(test) builds, never a real key.
pub fn simulated_route(to: &ModelRef) -> Option<Route> {
    ROUTES.lock().ok()?.iter().find(|(model,_)| model==to).map(|(_,route)| route.clone())
}
pub fn options(s: &App) -> Vec<(String,String,Option<String>)> {
    super::assistant_view::model_picks(s).0
}
fn usage(kind: &str, data: &serde_json::Value) -> (Option<u64>,Option<u64>,Option<u64>) {
    (None,None,ai::tokens_used(kind,data))
}
#[test]
fn m14_red_provider_usage_reports_input_and_output_separately() {
    let openai = serde_json::json!({"usage":{"prompt_tokens":13,"completion_tokens":7,"total_tokens":20}});
    assert_eq!(usage("openai", &openai), (Some(13),Some(7),Some(20)));
}
