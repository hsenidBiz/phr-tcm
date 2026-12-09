use serde_json::Value;
use v2_lib::skills::pairwise::{pairwise, pairwise_json};

fn param(arg: &str) -> (String, Vec<String>) {
    let (n, v) = arg.split_once('=').unwrap();
    (n.to_string(), v.split(',').map(str::to_string).collect())
}

fn rows(args: &[&str]) -> Vec<String> {
    let params: Vec<_> = args.iter().map(|a| param(a)).collect();
    pairwise(&params).unwrap().iter().map(|r| r.join("|")).collect()
}

// The expected rows below were printed by `python -I pairwise.py ...` (the published script).
#[test]
fn pairwise_matches_python() {
    assert_eq!(
        rows(&["Size=Small,Medium,Large", "Delivery=Now,Scheduled,Pick-up", "City=A,B,C"]),
        [
            "Small|Now|A", "Small|Scheduled|B", "Small|Pick-up|C", "Medium|Now|B", "Medium|Scheduled|A", "Large|Now|C",
            "Large|Pick-up|A", "Medium|Scheduled|C", "Medium|Pick-up|B", "Large|Scheduled|B",
        ]
    );
    // spaces trimmed, an empty value dropped, a name used twice kept
    assert_eq!(
        rows(&[" Os = Win , Mac ,Linux,Win2 ", "Browser=Edge,Chrome,,Firefox", "Lang=en,fr", "Role=a,b,c", "Os=p,q"]),
        [
            "Win|Edge|en|a|p", "Win|Chrome|fr|b|q", "Mac|Firefox|en|c|q", "Linux|Edge|fr|c|p", "Win2|Chrome|en|b|p",
            "Win2|Firefox|fr|a|q", "Mac|Edge|fr|b|p", "Linux|Chrome|en|a|q", "Linux|Firefox|en|b|p", "Win2|Edge|en|c|q",
            "Win|Chrome|en|c|p", "Mac|Chrome|en|a|p", "Win|Firefox|en|a|p",
        ]
    );
    assert_eq!(
        rows(&["A=1,2,3,4", "B=a,b,c", "C=x,y", "D=m,n,o"]),
        [
            "1|a|x|m", "1|b|y|n", "2|a|y|o", "2|c|x|n", "3|b|x|o", "3|c|y|m", "4|a|x|n", "4|b|y|m", "1|c|x|o", "2|b|x|m",
            "3|a|x|n", "4|c|x|o",
        ]
    );
}

#[test]
fn the_json_answer_carries_names_and_rows() {
    let (code, text) = pairwise_json(r#"{"parameters":["A=1,2","B=x,y"]}"#);
    assert_eq!(code, 200, "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["names"], serde_json::json!(["A", "B"]));
    assert_eq!(v["rows"], serde_json::json!([["1", "x"], ["1", "y"], ["2", "x"], ["2", "y"]]));
    assert_eq!(v["pairs"], 4);
    assert_eq!(v["combinations"], 4);
}

fn refused(body: &str) -> String {
    let (code, text) = pairwise_json(body);
    assert_eq!(code, 400, "{text}");
    serde_json::from_str::<Value>(&text).unwrap()["error"].as_str().unwrap().to_string()
}

#[test]
fn pairwise_caps() {
    // 21 parameters
    let many: Vec<String> = (0..21).map(|i| format!("\"P{i}=a,b\"")).collect();
    assert!(refused(&format!(r#"{{"parameters":[{}]}}"#, many.join(","))).contains("20 parameters"));
    // 51 values
    let values: Vec<String> = (0..51).map(|i| format!("v{i}")).collect();
    let big = format!(r#"{{"parameters":["A={}","B=x,y"]}}"#, values.join(","));
    assert!(refused(&big).contains("50 values"));
    // more than 50 000 combinations
    let vals: Vec<String> = (0..40).map(|i| format!("v{i}")).collect();
    let v = vals.join(",");
    let wide = format!(r#"{{"parameters":["A={v}","B={v}","C={v}"]}}"#);
    assert!(refused(&wide).contains("50000 combinations"));
    // same bounds on the plain function
    let p: Vec<_> = (0..21).map(|i| (format!("P{i}"), vec!["a".to_string(), "b".to_string()])).collect();
    assert!(pairwise(&p).is_err());
}

#[test]
fn pairwise_odd_input_no_panic() {
    for body in [
        "",
        "{}",
        r#"{"parameters":[]}"#,
        r#"{"parameters":["A=1,2"]}"#,
        r#"{"parameters":["A","B=1,2"]}"#,
        r#"{"parameters":["=1,2","B=1,2"]}"#,
        r#"{"parameters":["A=,","B=1,2"]}"#,
        r#"{"parameters":["A=1","B=1,2"]}"#,
        r#"{"parameters":["A=1,1","B=1,2"]}"#,
        r#"{"parameters":["A==1,2","B=1,2"]}"#,
        r#"{"parameters":["A=1,2","A=1,2"]}"#,
        r#"{"parameters":[7]}"#,
    ] {
        let (code, _) = pairwise_json(body);
        assert!(code == 200 || code == 400, "{body}: {code}");
    }
    assert!(refused(r#"{"parameters":["A=1,1","B=1,2"]}"#).contains("listed twice"));
    assert!(refused(r#"{"parameters":["A","B=1,2"]}"#).contains("Name=value,value"));
    assert_eq!(pairwise_json(r#"{"parameters":["A=1,2","A=1,2"]}"#).0, 200);
    assert!(pairwise(&[]).is_err());
}
