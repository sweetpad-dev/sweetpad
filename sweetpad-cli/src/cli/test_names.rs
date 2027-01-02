//! Check the names `--only-testing` was given against the tests that exist
//! (CLI_DESIGN §9y).
//!
//! `xcodebuild` ignores an `-only-testing:` name that matches no test and
//! reports success, so a misspelled name looks like a passing test. The usual
//! way to get one is a Swift Testing test named without its `()`, which
//! `xcodebuild` also ignores.

use crate::cli::config::edit_distance;

/// One `--only-testing` name, and what `xcodebuild` is given for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestName {
    pub typed: String,
    pub passed: Vec<String>,
}

impl TestName {
    /// `typed`, and beside it the same name with the `()` a Swift Testing test
    /// needs, when it reads like a function's.
    ///
    /// Given both spellings of an XCTest method, `xcodebuild` runs it twice,
    /// so a name starting with `test`, as XCTest's test methods do, is passed
    /// as it was typed. A class or suite with a lowercase name ignores the
    /// spelling that isn't its own, and so does a test added at run time the
    /// way Quick adds them, which runs only without the `()`.
    ///
    /// That leaves a method of a test class that is no test: XCTest runs
    /// `helper` when it is named outright, and twice when named both ways.
    /// Nothing short of the scheme's list tells it from the others.
    pub fn new(typed: &str) -> Self {
        let mut passed = vec![typed.to_string()];
        if reads_like_a_function(typed) {
            passed.push(format!("{typed}()"));
        }
        Self {
            typed: typed.to_string(),
            passed,
        }
    }

    /// `typed` passed as it is.
    pub fn verbatim(typed: &str) -> Self {
        Self {
            typed: typed.to_string(),
            passed: vec![typed.to_string()],
        }
    }

    /// Pass the one test the name can mean as the scheme's own list spells it.
    /// The list writes `()` after an XCTest method too, and `xcodebuild` takes
    /// that. A name that fits no test, or more than one, is passed as typed.
    fn settle(&mut self, listed: &[String]) {
        let listed_as_typed = listed.iter().any(|test| selects(&self.typed, test));
        self.passed = match only_overload(&self.typed, listed) {
            Some(test) if !listed_as_typed => vec![test.to_string()],
            _ => vec![self.typed.clone()],
        };
    }
}

/// Settle every name against the scheme's tests (see [`TestName::settle`]).
pub fn settle(names: &mut [TestName], listed: &Listing) {
    for name in names {
        name.settle(&listed.tests);
    }
}

/// What a run's tests say about the names it was given.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct NameCheck {
    /// Names whose test ran under another spelling, as `(typed, correct)`.
    pub corrected: Vec<(String, String)>,
    pub unmatched: Vec<Unmatched>,
}

impl NameCheck {
    /// One line per name to get right next time.
    pub fn messages(&self) -> Vec<String> {
        self.corrected
            .iter()
            .map(|(typed, correct)| {
                format!("'{typed}' ran as '{correct}'; use that name next time")
            })
            .chain(self.unmatched.iter().map(Unmatched::message))
            .collect()
    }
}

/// A name no test ran for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unmatched {
    pub typed: String,
    /// What `xcodebuild` was given for it ([`TestName::passed`]).
    passed: Vec<String>,
    pub why: Why,
}

impl Unmatched {
    pub fn new(name: &TestName) -> Self {
        Self {
            typed: name.typed.clone(),
            passed: name.passed.clone(),
            why: Why::Unknown(None),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    /// No test has this name; the closest one that exists, if any is close.
    Unknown(Option<String>),
    /// The one test it can be has `()` after its name, and this is it. A
    /// Swift Testing test was named without them. An XCTest method may be,
    /// so then the test plan leaves it out.
    Bare(String),
    /// The test exists, and the scheme's test plan or `--skip-testing` left
    /// it out.
    LeftOut,
}

impl Unmatched {
    pub fn message(&self) -> String {
        let typed = &self.typed;
        match &self.why {
            Why::Unknown(Some(close)) => {
                format!("'{typed}' matched no test; did you mean '{close}'?")
            }
            Why::Unknown(None) => format!("'{typed}' matched no test"),
            Why::Bare(called) => format!(
                "'{typed}' ran no test; did you mean '{called}'? If it's an XCTest method, \
                 the test plan leaves it out"
            ),
            Why::LeftOut => format!(
                "'{typed}' ran no test: it exists, but the test plan or '--skip-testing' leaves \
                 it out"
            ),
        }
    }

    pub fn suggestion(&self) -> Option<&str> {
        match &self.why {
            Why::Unknown(close) => close.as_deref(),
            Why::Bare(called) => Some(called),
            Why::LeftOut => None,
        }
    }
}

/// Compare `names` with the tests a run recorded, as `-only-testing:` takes
/// them.
pub fn check(names: &[TestName], ran: &[&str]) -> NameCheck {
    let mut result = NameCheck::default();
    for name in names {
        if ran.iter().any(|test| selects(&name.typed, test)) {
            continue;
        }
        let corrected = ran.iter().find(|test| {
            name.passed.iter().any(|passed| selects(passed, test))
                    // Another name, such as its suite's, ran it.
                    || (!name.typed.ends_with(')') && without_arguments(test) == name.typed)
        });
        if let Some(test) = corrected {
            result
                .corrected
                .push((name.typed.clone(), (*test).to_string()));
        } else {
            result.unmatched.push(Unmatched::new(name));
        }
    }
    result
}

/// Say of each unmatched name whether it exists and what it was close to,
/// from the scheme's own list of tests.
pub fn explain(unmatched: &mut [Unmatched], listed: &Listing) {
    for name in unmatched {
        name.why = listed.why(name);
    }
}

/// The names that fit none of the scheme's tests, each explained. For the
/// check before a run, once [`settle`] has corrected what it can.
pub fn missing(names: &[TestName], listed: &Listing) -> Vec<Unmatched> {
    let mut unmatched: Vec<Unmatched> = names
        .iter()
        .filter(|name| {
            !listed.tests.iter().any(|test| {
                selects(&name.typed, test) || name.passed.iter().any(|p| selects(p, test))
            })
        })
        .map(Unmatched::new)
        .collect();
    explain(&mut unmatched, listed);
    unmatched
}

/// Whether `name` picks `test`, where `test` is spelled as the result bundle
/// has it: `()` on a Swift Testing test and not on an XCTest method. A target
/// or suite picks everything under it. A Swift Testing test named without its
/// `()` is not picked, as `xcodebuild` has it.
fn selects(name: &str, test: &str) -> bool {
    let name = name.trim_end_matches('/');
    test == name
        || name.strip_suffix("()") == Some(test)
        || test
            .strip_prefix(name)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// Whether the last part of a `Target/…/name` is spelled like a function that
/// can't be an XCTest method, with no argument list yet.
fn reads_like_a_function(name: &str) -> bool {
    name.rsplit_once('/').is_some_and(|(_, last)| {
        last.starts_with(|c: char| c.is_lowercase() || c == '_')
            && !can_be_xctest(name)
            && last.chars().all(|c| c.is_alphanumeric() || c == '_')
    })
}

/// Whether `name` can be an XCTest method's: those start with `test`.
fn can_be_xctest(name: &str) -> bool {
    name.rsplit('/')
        .next()
        .is_some_and(|last| last.starts_with("test"))
}

/// A test's name without its argument list: `T/Suite/add` for
/// `T/Suite/add(x:)`.
fn without_arguments(test: &str) -> &str {
    let last = test.rfind('/').map_or(0, |slash| slash + 1);
    test[last..]
        .find('(')
        .map_or(test, |paren| &test[..last + paren])
}

/// The one test `name` can mean once argument lists are ignored.
fn only_overload<'a>(name: &str, listed: &'a [String]) -> Option<&'a str> {
    let bare = without_arguments(name);
    let mut fits = listed.iter().filter(|test| without_arguments(test) == bare);
    let test = fits.next()?;
    fits.next().is_none().then_some(test.as_str())
}

/// The test, suite or target closest to `name`.
fn closest(name: &str, listed: &[String]) -> Option<String> {
    let bare = without_arguments(name);
    if let Some(test) = listed.iter().find(|test| without_arguments(test) == bare) {
        return Some(test.clone());
    }
    let wanted = bare.to_lowercase();
    // A third of the last part may differ, and always a letter or two.
    let last = wanted.rsplit('/').next().unwrap_or(&wanted);
    let limit = (last.chars().count() / 3).max(2);
    listed
        .iter()
        .flat_map(|test| {
            let suites = test.match_indices('/').map(|(slash, _)| &test[..slash]);
            suites.chain(std::iter::once(test.as_str()))
        })
        .filter(|candidate| candidate.matches('/').count() == wanted.matches('/').count())
        .map(|candidate| {
            let distance = edit_distance(&without_arguments(candidate).to_lowercase(), &wanted);
            (distance, candidate)
        })
        .filter(|(distance, _)| *distance <= limit)
        .min()
        .map(|(_, candidate)| candidate.to_string())
}

/// The scheme's tests, as `xcodebuild -enumerate-tests` lists them: `()`
/// after an XCTest method as after a Swift Testing test.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Listing {
    tests: Vec<String>,
    /// The ones the listing's own `-only-testing:` names select, which tells
    /// the two frameworks apart: `T/Class/testOne` selects an XCTest method
    /// and no Swift Testing test.
    selected: Vec<String>,
}

impl Listing {
    /// Read the JSON `xcodebuild -enumerate-tests` writes. `None` when it
    /// couldn't list them: with nothing built it still exits 0, and says so
    /// only under `errors`.
    pub fn parse(json: &str) -> Option<Self> {
        let root: serde_json::Value = serde_json::from_str(json).ok()?;
        if root
            .get("errors")
            .and_then(serde_json::Value::as_array)
            .is_some_and(|errors| !errors.is_empty())
        {
            return None;
        }
        let plans = root.get("values")?.as_array()?;
        let listed = |lists: &[&str]| {
            let mut tests: Vec<String> = plans
                .iter()
                .flat_map(|plan| lists.iter().filter_map(|list| plan.get(*list)?.as_array()))
                .flatten()
                .filter_map(|test| test.get("identifier")?.as_str().map(str::to_string))
                .collect();
            tests.sort();
            tests.dedup();
            tests
        };
        let tests = listed(&["enabledTests", "disabledTests"]);
        (!tests.is_empty()).then(|| Self {
            tests,
            selected: listed(&["enabledTests"]),
        })
    }

    /// Why nothing ran for `name`.
    fn why(&self, name: &Unmatched) -> Why {
        // `selects` takes a name with `()` for a test listed without, which
        // `xcodebuild` doesn't for one added at run time.
        let exists = |spelling: &str| {
            let under = format!("{spelling}/");
            self.tests
                .iter()
                .any(|test| test == spelling || test.starts_with(&under))
        };
        if exists(&name.typed) || name.passed.iter().any(|passed| exists(passed)) {
            return Why::LeftOut;
        }
        let called = format!("{}()", name.typed);
        if can_be_xctest(&name.typed) && self.tests.contains(&called) {
            return if self.selected.contains(&called) {
                Why::LeftOut
            } else {
                Why::Bare(called)
            };
        }
        Why::Unknown(closest(&name.typed, &self.tests))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owned(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| (*n).to_string()).collect()
    }

    /// What `xcodebuild -enumerate-tests` lists on Xcode 27: `()` after an
    /// XCTest method, and none after one added at run time.
    fn listed() -> Listing {
        selecting(&[])
    }

    /// [`listed`], listed by names that select `selected`.
    fn selecting(selected: &[&str]) -> Listing {
        let tests = owned(&[
            "AppTests/LegacyTests/testOne()",
            "AppTests/DynamicTests/describes_something",
            "AppTests/SessionTests/logout()",
            "AppTests/SessionTests/testLogin()",
            "AppTests/SessionTests/add(x:)",
            "AppTests/SessionTests/Inner/deep()",
            "AppTests/bare()",
        ]);
        Listing {
            tests,
            selected: owned(selected),
        }
    }

    /// Why nothing ran for `typed`.
    fn why(typed: &str, listed: &Listing) -> Unmatched {
        let mut unmatched = [Unmatched::new(&TestName::new(typed))];
        explain(&mut unmatched, listed);
        let [name] = unmatched;
        name
    }

    #[test]
    fn only_a_name_no_xctest_method_can_have_is_passed_twice() {
        for (typed, passed) in [
            ("App/S/logout", &["App/S/logout", "App/S/logout()"][..]),
            ("App/bare", &["App/bare", "App/bare()"]),
            // XCTest would run it twice.
            ("App/S/testOne", &["App/S/testOne"]),
            ("App/S/logout()", &["App/S/logout()"]),
            ("App/S/add(x:)", &["App/S/add(x:)"]),
            ("App/LoginTests", &["App/LoginTests"]),
            // A target alone.
            ("app", &["app"]),
        ] {
            assert_eq!(TestName::new(typed).passed, owned(passed), "{typed}");
        }
    }

    #[test]
    fn a_runs_tests_say_which_names_were_wrong() {
        let names: Vec<TestName> = [
            "AppTests/SessionTests/logout",
            "AppTests/LegacyTests/testOne",
            "AppTests/LegacyTests/testOne()",
            "AppTests/SessionTests",
            "AppTests/Session",
        ]
        .into_iter()
        .map(TestName::new)
        .collect();
        let found = check(
            &names,
            &[
                "AppTests/SessionTests/logout()",
                "AppTests/LegacyTests/testOne",
            ],
        );
        assert_eq!(
            found.corrected,
            [(
                "AppTests/SessionTests/logout".to_string(),
                "AppTests/SessionTests/logout()".to_string()
            )]
        );
        let unmatched: Vec<&str> = found.unmatched.iter().map(|u| u.typed.as_str()).collect();
        assert_eq!(unmatched, ["AppTests/Session"]);
    }

    #[test]
    fn a_wrong_name_gets_the_closest_real_one() {
        for (typed, close) in [
            (
                "AppTests/SessionTests/testLogin",
                Some("AppTests/SessionTests/testLogin()"),
            ),
            (
                "AppTests/SessionTests/add",
                Some("AppTests/SessionTests/add(x:)"),
            ),
            (
                "AppTests/SessionTests/logot()",
                Some("AppTests/SessionTests/logout()"),
            ),
            ("AppTests/SesionTests", Some("AppTests/SessionTests")),
            (
                "AppTests/DynamicTests/describes_something()",
                Some("AppTests/DynamicTests/describes_something"),
            ),
            ("AppTests/Payments", None),
        ] {
            assert_eq!(why(typed, &listed()).suggestion(), close, "{typed}");
        }
    }

    #[test]
    fn a_test_the_plan_leaves_out_is_not_called_misspelled() {
        for typed in [
            "AppTests/SessionTests/logout()",
            "AppTests/SessionTests/logout",
            "AppTests/LegacyTests",
        ] {
            assert_eq!(why(typed, &listed()).why, Why::LeftOut, "{typed}");
        }
    }

    #[test]
    fn an_xctest_method_left_out_is_told_from_a_test_missing_its_parentheses() {
        // Both are listed with `()`, and only the XCTest one is selected by
        // its name without them.
        let listed = selecting(&["AppTests/LegacyTests/testOne()"]);
        assert_eq!(
            why("AppTests/LegacyTests/testOne", &listed).why,
            Why::LeftOut
        );
        assert_eq!(
            why("AppTests/SessionTests/testLogin", &listed).why,
            Why::Bare("AppTests/SessionTests/testLogin()".to_string())
        );
    }

    #[test]
    fn a_test_its_suites_name_ran_is_corrected() {
        let names = ["AppTests/SessionTests", "AppTests/SessionTests/testLogin"].map(TestName::new);
        let found = check(&names, &["AppTests/SessionTests/testLogin()"]);
        assert!(found.unmatched.is_empty(), "{found:?}");
        assert_eq!(
            found.corrected,
            [(
                "AppTests/SessionTests/testLogin".to_string(),
                "AppTests/SessionTests/testLogin()".to_string()
            )]
        );
    }

    #[test]
    fn the_schemes_list_settles_each_name_on_one_spelling() {
        for (typed, passed) in [
            ("AppTests/SessionTests/add", "AppTests/SessionTests/add(x:)"),
            (
                "AppTests/SessionTests/testLogin",
                "AppTests/SessionTests/testLogin()",
            ),
            (
                "AppTests/DynamicTests/describes_something",
                "AppTests/DynamicTests/describes_something",
            ),
            ("AppTests/SessionTests", "AppTests/SessionTests"),
        ] {
            let mut names = [TestName::new(typed)];
            settle(&mut names, &listed());
            assert_eq!(names[0].passed, [passed], "{typed}");
            assert!(missing(&names, &listed()).is_empty(), "{typed}");
        }
        let mut names = [TestName::new("AppTests/SessionTests/nope")];
        settle(&mut names, &listed());
        // It may be a method XCTest would run twice under both spellings.
        assert_eq!(names[0].passed, ["AppTests/SessionTests/nope"]);
        assert_eq!(missing(&names, &listed()).len(), 1);
    }

    #[test]
    fn a_listing_with_errors_is_no_listing() {
        let json = r#"{"errors":[],"values":[{"testPlan":"App",
            "disabledTests":[{"identifier":"T/S/b()"}],
            "enabledTests":[{"identifier":"T/S/a()"}]}]}"#;
        assert_eq!(
            Listing::parse(json),
            Some(Listing {
                tests: owned(&["T/S/a()", "T/S/b()"]),
                selected: owned(&["T/S/a()"]),
            })
        );
        // What an unbuilt project gets, with exit 0.
        let unbuilt = r#"{"errors":["xctest (1) encountered an error"],
            "values":[{"enabledTests":[{"identifier":"T"}],"disabledTests":[]}]}"#;
        assert_eq!(Listing::parse(unbuilt), None);
    }
}
