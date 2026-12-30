//! Finding the one thing a typed or spoken name means. Nothing in the files has an id.

/// Why no single item could be picked.
#[derive(Debug, PartialEq, Eq)]
pub enum NoMatch<'a, T> {
    NotFound,
    /// Every item the name could mean.
    Ambiguous(Vec<&'a T>),
}

fn fold(name: &str) -> String {
    let words: Vec<_> = name.split_whitespace().collect();
    words.join(" ").to_lowercase()
}

/// The item called `wanted`, ignoring case and spacing. Exact names win; only when there is none
/// does a name that merely contains `wanted` count.
pub fn find_one<'a, T>(
    wanted: &str,
    items: &'a [T],
    names: impl Fn(&T) -> Vec<String>,
) -> Result<&'a T, NoMatch<'a, T>> {
    let wanted = fold(wanted);
    if wanted.is_empty() {
        return Err(NoMatch::NotFound);
    }
    let matching = |fits: &dyn Fn(&str) -> bool| -> Vec<&'a T> {
        let any = |item: &&T| names(item).iter().any(|n| fits(&fold(n)));
        items.iter().filter(any).collect()
    };
    let mut hits = matching(&|n| n == wanted);
    if hits.is_empty() {
        hits = matching(&|n| n.contains(&wanted));
    }
    match hits[..] {
        [] => Err(NoMatch::NotFound),
        [one] => Ok(one),
        _ => Err(NoMatch::Ambiguous(hits)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find<'a>(wanted: &str, items: &'a [&str]) -> Result<&'a &'a str, NoMatch<'a, &'a str>> {
        find_one(wanted, items, |s| vec![s.to_string()])
    }

    #[test]
    fn case_and_spacing_do_not_matter() {
        assert_eq!(
            find("  write   ESSAY ", &["Write essay"]),
            Ok(&"Write essay")
        );
    }

    #[test]
    fn an_exact_name_beats_names_that_contain_it() {
        assert_eq!(find("gym", &["Gym bag", "Gym"]), Ok(&"Gym"));
        assert_eq!(find("bag", &["Gym bag", "Gym"]), Ok(&"Gym bag"));
    }

    #[test]
    fn several_hits_are_all_named_and_none_is_picked() {
        let items = ["Read ch 1", "Read ch 2", "Walk"];
        let both = NoMatch::Ambiguous(vec![&items[0], &items[1]]);
        assert_eq!(find("read", &items), Err(both));
        let same = ["Walk", "walk"];
        let both = NoMatch::Ambiguous(vec![&same[0], &same[1]]);
        assert_eq!(find("walk", &same), Err(both));
    }

    #[test]
    fn nothing_and_an_empty_name_find_nothing() {
        assert_eq!(find("swim", &["Walk"]), Err(NoMatch::NotFound));
        assert_eq!(find("  ", &["Walk"]), Err(NoMatch::NotFound));
    }

    #[test]
    fn any_of_an_items_names_counts() {
        let items = [("Water", "h2o"), ("Coffee", "brew")];
        let found = find_one("H2O", &items, |i| vec![i.0.into(), i.1.into()]);
        assert_eq!(found, Ok(&items[0]));
    }
}
