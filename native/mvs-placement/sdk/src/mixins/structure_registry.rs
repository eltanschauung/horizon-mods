fn adjust_mvs_placement(
    overrides: &WorldgenOverrides,
    bundle: &str,
    base: &mut BTreeMap<String, String>,
) {
    mod_mvs_placement::rewrite(overrides.config_root(), bundle, base);
}
