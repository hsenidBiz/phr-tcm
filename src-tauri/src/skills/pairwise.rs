//! `pairwise`: a port of the published `pairwise.py`. Given parameters and
//! their values it returns a short list of combinations in which every value
//! of each parameter meets every value of each other parameter at least once.
//! Same input, same rows, in the same order: the first combination that
//! covers the most uncovered pairs wins a tie, as the script does.

use serde::Deserialize;
use serde_json::json;

/// Combinations the greedy search compares (the script's own limit).
const COMBINATION_LIMIT: u64 = 50_000;
const MAX_PARAMETERS: usize = 20;
const MAX_VALUES: usize = 50;
const MAX_ROWS: usize = 10_000;
const MAX_ARG_ECHO: usize = 60;

const NEED_TWO: &str = "Give at least two parameters, each written as Name=value,value.";

fn too_many_parameters() -> String {
    format!("{MAX_PARAMETERS} parameters is the most this can combine. Split them into two sets.")
}

/// One parameter, as the script reads it: name and values trimmed, empty
/// values dropped. Refuses what the script refuses.
fn read_parameter(name: &str, values: &[String]) -> Result<(String, Vec<String>), String> {
    let name = name.trim();
    let values: Vec<String> = values.iter().map(|v| v.trim().to_string()).filter(|v| !v.is_empty()).collect();
    if name.is_empty() || values.len() < 2 {
        return Err(format!("The parameter {name:?} needs a name and at least two values: write it as Name=value,value."));
    }
    if values.len() > MAX_VALUES {
        return Err(format!("{name}: {MAX_VALUES} values is the most one parameter can have. Group some values first."));
    }
    let mut seen = std::collections::HashSet::new();
    if !values.iter().all(|v| seen.insert(v.as_str())) {
        return Err(format!("{name}: a value is listed twice"));
    }
    Ok((name.to_string(), values))
}

fn read_all(params: &[(String, Vec<String>)]) -> Result<Vec<(String, Vec<String>)>, String> {
    if params.len() < 2 {
        return Err(NEED_TWO.to_string());
    }
    if params.len() > MAX_PARAMETERS {
        return Err(too_many_parameters());
    }
    params.iter().map(|(n, v)| read_parameter(n, v)).collect()
}

/// The combinations to test, one row of values per combination.
pub fn pairwise(params: &[(String, Vec<String>)]) -> Result<Vec<Vec<String>>, String> {
    Ok(solve(&read_all(params)?)?.0)
}

/// Rows, the number of value pairs they cover, and the number of combinations.
fn solve(params: &[(String, Vec<String>)]) -> Result<(Vec<Vec<String>>, usize, u64), String> {
    let n = params.len();
    let lens: Vec<usize> = params.iter().map(|(_, v)| v.len()).collect();
    let mut total: u64 = 1;
    for l in &lens {
        total = total.saturating_mul(*l as u64);
        if total > COMBINATION_LIMIT {
            return Err(format!(
                "That is more than {COMBINATION_LIMIT} combinations to compare. Group the values of a parameter first, or split the parameters into two sets."
            ));
        }
    }
    let total = total as usize;

    // pair (i, a, j, b), i < j, has one slot
    let mut offset = vec![vec![0usize; n]; n];
    let mut all_pairs = 0usize;
    for i in 0..n {
        for j in i + 1..n {
            offset[i][j] = all_pairs;
            all_pairs += lens[i] * lens[j];
        }
    }
    let pair_count = n * (n - 1) / 2;

    // Every combination in product order (the last parameter changes fastest) with its pair slots.
    let mut choice = vec![0usize; n];
    let mut slots: Vec<u32> = Vec::with_capacity(total * pair_count);
    for _ in 0..total {
        for i in 0..n {
            for j in i + 1..n {
                slots.push((offset[i][j] + choice[i] * lens[j] + choice[j]) as u32);
            }
        }
        for k in (0..n).rev() {
            choice[k] += 1;
            if choice[k] < lens[k] {
                break;
            }
            choice[k] = 0;
        }
    }

    let mut uncovered = vec![true; all_pairs];
    let mut left = all_pairs;
    let mut picked: Vec<usize> = Vec::new();
    while left > 0 {
        let mut best = 0usize;
        let mut best_gain = 0usize;
        for c in 0..total {
            let gain = slots[c * pair_count..(c + 1) * pair_count].iter().filter(|s| uncovered[**s as usize]).count();
            if gain > best_gain {
                best = c;
                best_gain = gain;
            }
        }
        if best_gain == 0 {
            break;
        }
        for s in &slots[best * pair_count..(best + 1) * pair_count] {
            if std::mem::replace(&mut uncovered[*s as usize], false) {
                left -= 1;
            }
        }
        picked.push(best);
        if picked.len() > MAX_ROWS {
            return Err(format!("That needs more than {MAX_ROWS} combinations. Group the values of a parameter first."));
        }
    }

    let rows = picked
        .into_iter()
        .map(|mut c| {
            // the combination's number in product order, back to one value per parameter
            let mut row = vec![String::new(); n];
            for k in (0..n).rev() {
                row[k] = params[k].1[c % lens[k]].clone();
                c /= lens[k];
            }
            row
        })
        .collect();
    Ok((rows, all_pairs, total as u64))
}

#[derive(Deserialize)]
struct Body {
    parameters: Vec<String>,
}

fn reply(code: u16, msg: &str) -> (u16, String) {
    (code, json!({ "error": msg }).to_string())
}

/// `{"parameters": ["Size=Small,Medium,Large", ...]}` in; the combinations out.
pub fn pairwise_json(body: &str) -> (u16, String) {
    let Ok(req) = serde_json::from_str::<Body>(body) else {
        return reply(400, "Give the parameters as a list of text, each written as Name=value,value.");
    };
    if req.parameters.len() > MAX_PARAMETERS {
        return reply(400, &too_many_parameters());
    }
    let mut params = Vec::new();
    for arg in &req.parameters {
        let (name, sep, values) = match arg.split_once('=') {
            Some((n, v)) => (n, true, v),
            None => (arg.as_str(), false, ""),
        };
        let values: Vec<String> = values.split(',').map(str::to_string).collect();
        if !sep {
            let shown: String = arg.chars().take(MAX_ARG_ECHO).collect();
            return reply(400, &format!("Cannot read {shown:?}: write it as Name=value,value with at least two values."));
        }
        params.push((name.to_string(), values));
    }
    let read = match read_all(&params) {
        Ok(r) => r,
        Err(e) => return reply(400, &e),
    };
    match solve(&read) {
        Ok((rows, pairs, combinations)) => (
            200,
            json!({
                "names": read.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(),
                "rows": rows,
                "pairs": pairs,
                "combinations": combinations,
            })
            .to_string(),
        ),
        Err(e) => reply(400, &e),
    }
}
