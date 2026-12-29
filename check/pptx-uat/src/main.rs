#[path="../../../native/src/pages/bot_documents/pptx.rs"]
mod pptx;
fn main(){
 let body="## H1 observed results (USD)\nH1 revenue $750,000; EBITDA $180,000; gross margin 40%.\nSource: synthetic finance scenario.\n## Q3 revenue forecast (USD)\n| Period | Actual | Forecast |\n| --- | --- | --- |\n| Jul | | 160000 |\n| Aug | | 170000 |\n| Sep | | 180000 |\nSource: synthetic scenario, explicit test values\nAssumptions: linear $10k/month increase, no actual Q3 observations\n## Q3 conditional result (USD)\nForecast revenue $510,000 and EBITDA $144,000; conditional, not actual.\nSource: synthetic test fixture\nAssumptions: supplied scenario only";
 std::fs::write("forecast.pptx",pptx::bytes_checked("Synthetic finance forecast",body,true).unwrap()).unwrap();
}
