fn main() {
    println!("cargo:rerun-if-changed=recursos");
    println!("cargo:rerun-if-changed=../../arte/pidi.ico");
    println!("cargo:rerun-if-changed=../../Cargo.toml");
    if std::env::var("CARGO_CFG_WINDOWS").is_ok() {
        // Se entrega con Pidi: lleva su mismo número.
        let pidi =
            std::fs::read_to_string("../../Cargo.toml").expect("falta el Cargo.toml de Pidi");
        let version = pidi.lines().find_map(|l| l.strip_prefix("version = \"")?.strip_suffix('"'));
        let version = version.expect("Pidi no dice su versión");
        let macros = [
            format!("VERSION={version}"),
            format!("VERSION_NUMERO={},0", version.replace('.', ",")),
        ];
        embed_resource::compile("recursos/firma.rc", embed_resource::ParamsMacros(&macros))
            .manifest_required()
            .expect("no se pudieron incluir el icono y el manifiesto");
    }
}
