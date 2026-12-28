//! What the property tests share: how many inputs, from which seed.
//!
//! A property test states a rule and tries it on many generated inputs. When
//! one breaks the rule it is cut down to the smallest that still does, and
//! printed: add that input to the module's ordinary tests with the fix.
//!
//! The seed is fixed, so a release's gates try the same inputs every time and
//! never fail by chance. To look further, with other inputs and more of them:
//! `PROPTEST_RNG_SEED=7 PROPTEST_CASES=20000 cargo test --test suite property`

use proptest::test_runner::{Config, RngSeed};

pub fn config(cases: u32) -> Config {
    let from_env = Config::default();
    Config {
        cases: if std::env::var_os("PROPTEST_CASES").is_some() { from_env.cases } else { cases },
        rng_seed: match from_env.rng_seed {
            RngSeed::Random => RngSeed::Fixed(20_261_228),
            chosen => chosen,
        },
        // No file of past failures: an input worth keeping becomes a test.
        failure_persistence: None,
        ..from_env
    }
}
