//! Les règles `Edit` de ce que Lydite protège d'office de toute main, écrites ici en entier, sans passer par le code :
//! une fausse `claude` fidèle les dit telles qu'elle les a reçues. `@BAC@` y tient la place du bac de la main.

/// Chaque nom protégé d'office, à la racine du bac comme à toute profondeur.
pub fn d_office() -> [String; 16] {
    [
        "AGENTS.md",
        "AGENTS.override.md",
        "CLAUDE.md",
        "CLAUDE.local.md",
        "GEMINI.md",
        ".hermes.md",
        "HERMES.md",
        ".cursorrules",
        "lydite.project",
        ".agents/hooks.json",
        ".agents/skills/**",
        ".codex/**",
        ".cursor/rules/**",
        ".gemini/**",
        ".hermes/**",
        ".vibe/**",
    ]
    .map(|nom| format!("Edit(@BAC@/**/{nom})"))
}
