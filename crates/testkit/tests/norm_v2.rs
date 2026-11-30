//! 全部 `parse` 黄金样例都能转换成规范化树（P2 清单第 5 项），条目数与 2.x 原树一致。

use bili23_testkit::load;
use bili23_testkit::norm::{from_v2, items};
use serde_json::Value;

fn count_items(n: &Value) -> usize {
    let attr = n["attribute"].as_u64().unwrap_or(0);
    let kids: usize = n["children"]
        .as_array()
        .map_or(0, |c| c.iter().map(count_items).sum());
    if attr == 0 || attr & (1 << 15) != 0 {
        kids
    } else {
        1 + kids
    }
}

#[test]
fn every_parse_case_converts() {
    bili23_testkit::require_fixtures!("golden/parse");
    let cases = load("parse");
    assert_eq!(cases.len(), 34);
    for case in &cases {
        let t = from_v2(&case.output).unwrap_or_else(|e| panic!("{}：{e}", case.case));
        let expected = if case.output["tree"].is_null() {
            0
        } else {
            count_items(&case.output["tree"])
        };
        assert_eq!(items(&t).len(), expected, "{}", case.case);
        let orders: Vec<u64> = items(&t).iter().map(|i| i.order).collect();
        assert_eq!(
            orders,
            (1..=orders.len() as u64).collect::<Vec<_>>(),
            "{} 的序号不连续",
            case.case
        );
        assert_eq!(
            t.error.is_some(),
            case.case.starts_with("lesson."),
            "{}",
            case.case
        );
    }
}
