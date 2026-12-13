use super::{NUMERIC_VERSION, SEMVER, VERSION};

#[test]
fn cargo_and_product_versions_describe_the_same_release() {
    let core = VERSION.split(['-', '+']).next().unwrap();
    let mut parts: Vec<u64> = core.split('.').map(|part| part.parse().unwrap()).collect();
    assert!((2..=3).contains(&parts.len()), "{VERSION}");
    parts.resize(3, 0);
    let [major, minor, patch] = parts[..] else {
        unreachable!()
    };
    assert_eq!(NUMERIC_VERSION, format!("{major}.{minor}.{patch}"));
    assert_eq!(
        SEMVER,
        format!("{NUMERIC_VERSION}{}", &VERSION[core.len()..])
    );
}
