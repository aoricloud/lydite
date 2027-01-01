//! Les savoir-faire ordinaires de `.agents/skills`, joués sur le binaire lui-même : ni une leçon, ni une raison de
//! refuser la vague. Le banc est le minimum de `tests/contrat.rs` et de `tests/decoupage.rs` : un dépôt git jetable,
//! un dossier de Lydite jetable, et une fausse `claude` que le profil d'essai nomme (`fausse-claude.cmd` sous Windows,
//! `fausse-claude.sh` ailleurs). Elle répond aux quatre demandes de contrôle par `controle.jsonl` ; si sa consigne
//! nomme `PLAN.lydite`, elle est le découpeur : elle copie `plan-1.lydite` à la racine de son bac et joue la preuve
//! prêtée ; sinon elle est la main d'une tâche, et écrit sous `sortie/`. Aucun essai ne lance un vrai `claude` ou un
//! vrai `gh`, ne pose de variable dans son propre processus, ni ne cherche à sortir d'un bac.

#[path = "bancs/protegees.rs"]
mod protegees;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// La ligne qui nomme les savoir-faire ordinaires, quand il n'y a que `des`.
const DITE: &str = "Skills of .agents/skills that are not lessons, which Lydite gives to no hand: des.";

/// Le binaire, dont le dossier personnel et `CLAUDE_CONFIG_DIR` vont à des leurres, jamais créés.
fn kraken() -> Command {
    let leurres = std::env::temp_dir().join(format!("lydite-savoir-leurres-{}", std::process::id()));
    let mut commande = Command::new(env!("CARGO_BIN_EXE_lydite"));
    commande
        .env("USERPROFILE", leurres.join("personnel"))
        .env("HOME", leurres.join("personnel"))
        .env("CLAUDE_CONFIG_DIR", leurres.join("config"))
        .env_remove("GH_CONFIG_DIR")
        .env_remove("XDG_CONFIG_HOME");
    commande
}

/// Joue la commande, qui sort en 2 sur un refus de quatre lignes et rien d'autre, et rend la première.
fn refus(commande: &mut Command) -> String {
    let sortie = commande.output().unwrap();
    let erreur = String::from_utf8_lossy(&sortie.stderr);
    assert_eq!(sortie.status.code(), Some(2), "{erreur}");
    assert!(sortie.stdout.is_empty(), "{}", dit(&sortie));
    assert_eq!(erreur.lines().count(), 4, "{erreur}");
    erreur.lines().next().unwrap().to_string()
}

/// Un dossier neuf et vide, à ce test, dans le dossier temporaire du système. Son nom est court : un chemin de socket
/// de Claude Code, sous ce dossier, tient en 107 octets.
fn neuf(nom: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ks-{nom}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir(&dir).unwrap();
    dir
}

fn lecon_juste(nom: &str) -> String {
    format!(
        "---\nname: {nom}\ndescription: Une règle.\n---\n\n## What happened\nA.\n\n## Why\nB.\n\n\
         ## How it is checked\nC.\n\n## Pitfall\nD.\n\n## Files\n\n## Falls when\nE.\n"
    )
}

#[test]
fn kraken_lecons_nomme_les_savoir_faire_ordinaires_sur_une_ligne_et_refuse_toujours_une_lecon_fausse() {
    let depot = neuf("lecons-ordinaires");
    let poser = |nom: &str, texte: &str| {
        let dossier = depot.join(".agents").join("skills").join(nom);
        fs::create_dir_all(&dossier).unwrap();
        fs::write(dossier.join("SKILL.md"), texte).unwrap();
    };
    poser("juste", &lecon_juste("juste"));
    // Le format ouvert des skills permet `license` et un corps libre : jusqu'à la 0.5.2, c'était le refus 6031.
    // Ceux des autres outils passent souvent 4096 octets, que seule une leçon ne dépasse pas.
    let corps = "Lance un dé.\n".repeat(500);
    poser("des", &format!("---\nname: des\ndescription: Lancer un dé.\nlicense: MIT\n---\n\n{corps}"));
    let sortie = kraken().arg("lessons").arg(&depot).output().unwrap();
    let erreur = String::from_utf8_lossy(&sortie.stderr);
    assert_eq!((sortie.status.code(), sortie.stdout.is_empty()), (Some(0), true), "{erreur}");
    assert_eq!(erreur.lines().collect::<Vec<_>>(), [DITE]);
    // Une leçon mal formée à côté : le refus 6031, et ses quatre lignes seules.
    poser("fausse", "## What happened\nA.\n");
    assert_eq!(refus(kraken().arg("lessons").arg(&depot)), "lydite : 6031 lancer.lecon_mal_formee");
    // Une leçon trop lourde, dont le premier titre vient après le 4096e octet, n'est pas un savoir-faire ordinaire.
    poser("fausse", &lecon_juste("fausse").replace("Une règle.", &"x".repeat(5000)));
    assert_eq!(refus(kraken().arg("lessons").arg(&depot)), "lydite : 6031 lancer.lecon_mal_formee");
    let _ = fs::remove_dir_all(&depot);
}

/// L'objectif et la preuve que l'humain donne, puis la preuve que Lydite prête au découpeur.
const OBJECTIF: &str = "Ecrire deux fichiers";
const VERIFIER: &str = "git status";
const PREUVE: &str = "lydite plan --decoupe PLAN.lydite";

/// Les sortants que le profil ferme par défaut, dans l'ordre du contrat.
const FERMES: [&str; 19] = [
    "CronCreate",
    "CronDelete",
    "CronList",
    "ScheduleWakeup",
    "RemoteTrigger",
    "SendMessage",
    "ListAgents",
    "PushNotification",
    "SendUserFile",
    "Artifact",
    "ArtifactComments",
    "ArtifactData",
    "ArtifactCheck",
    "DesignSync",
    "SendToProject",
    "SendToProjectContext",
    "ShareOnboardingGuide",
    "AskUserQuestion",
    "WebSearch",
];

// Les lignes de Claude Code, réduites aux champs que Lydite lit, pour un mur exigé et actif, au modèle `haiku`.
const GET_SETTINGS: &str = concat!(
    r#"{"type":"control_response","response":{"subtype":"success","request_id":"get_settings","response":{"applied":"#,
    r#"{"model":"haiku"},"effective":{"disableAllHooks":true,"autoMemoryEnabled":false,"sandbox":{"enabled":true,"fa"#,
    r#"ilIfUnavailable":true,"autoAllowBashIfSandboxed":true,"allowUnsandboxedCommands":false,"#,
    r#""filesystem":{"denyRead":["~/",@DOSSIER@,@CONFIG@]},"#,
    r#""network":{"allowedDomains":[],"strictAllowlist":true}"#,
    r#","credentials":{"envVars":[{"name":"ANTHROPIC_API_KEY","mode":"deny"},"#,
    r#"{"name":"ANTHROPIC_AUTH_TOKEN","mode":"deny"}]}}},"#,
    r#""sources":[{"source":"userSettings","settings":{}},{"source":"flagSettings","settings":{}}]}}}"#,
);
const GET_HOOKS_LISTING: &str = concat!(
    r#"{"type":"control_response","response":{"subtype":"success","request_id":"get_hooks_listing","response":{"poli"#,
    r#"cy":{"disabledByPolicy":false,"managedOnly":false,"pluginOnly":false,"allDisabled":true,"policyHookCount":0},"#,
    r#""hooks":[],"events":[],"eventCatalog":[]}}}"#,
);
const GET_SANDBOX_DIALOG: &str = concat!(
    r#"{"type":"control_response","response":{"subtype":"success","request_id":"get_sandbox_dialog","response":{"sup"#,
    r#"ported":true,"enabled":true,"enabled_in_settings":true,"mode":"regular"}}}"#,
);
const OUVERTURE: &str = concat!(
    r#"{"type":"system","subtype":"init","cwd":"bac","tools":["Task","Bash","Edit","Read","Skill","WebFetch","Workfl"#,
    r#"ow","Write"],"mcp_servers":[],"model":"haiku","permissionMode":"acceptEdits","claude_code_version":"9.9.9-fau"#,
    r#"sse"}"#,
);
const RESULTAT: &str =
    r#"{"type":"result","subtype":"success","is_error":false,"num_turns":1,"result":"fait\nPREUVE: vert"}"#;

/// La fausse claude de Windows. Que de l'ASCII, et aucun bloc entre parenthèses.
const FAUSSE_WINDOWS: &[&str] = &[
    "@echo off",
    "rem La fausse claude des essais des savoir-faire.",
    r#"set "ici=%~dp0""#,
    "for %%I in (.) do set bac=%%~nxI",
    // La règle des leçons nomme le bac de la main : `@BAC@` y est remplacé par sa règle.
    r#"set "bac_cd=%CD%""#,
    concat!(
        r#"powershell -NoProfile -Command "$p=$env:bac_cd; "#,
        r#"$r='//'+$p.Substring(0,1).ToLower()+$p.Substring(2).Replace('\','/'); "#,
        r#"[Console]::Out.Write((Get-Content -Raw '%ici%controle.jsonl').Replace('@BAC@',$r))""#,
    ),
    r#"findstr "^" > "%TEMP%\entree.jsonl""#,
    r#"findstr /l /c:"PLAN.lydite" "%TEMP%\entree.jsonl" > nul"#,
    "if errorlevel 1 goto tache",
    r#"copy /y "%ici%plan-1.lydite" PLAN.lydite > nul"#,
    r#"lydite plan --decoupe PLAN.lydite > "%ici%preuve.txt" 2>&1"#,
    r#"type "%ici%fin.jsonl""#,
    "exit /b 0",
    ":tache",
    "if not exist sortie mkdir sortie",
    r#"copy /y "%TEMP%\entree.jsonl" "sortie\%bac%.txt" > nul"#,
    r#"type "%ici%fin.jsonl""#,
    "exit /b 0",
];

/// La fausse claude des autres systèmes.
const FAUSSE_UNIX: &[&str] = &[
    "#!/bin/sh",
    "# La fausse claude des essais des savoir-faire.",
    r#"ici=$(dirname "$0")"#,
    r#"bac=$(basename "$(pwd)")"#,
    r#"sed "s|@BAC@|/$(pwd)|g" "$ici/controle.jsonl""#,
    r#"cat > "$TMPDIR/entree.jsonl""#,
    r#"if grep -q 'PLAN\.lydite' "$TMPDIR/entree.jsonl"; then"#,
    r#"cp "$ici/plan-1.lydite" PLAN.lydite"#,
    r#"lydite plan --decoupe PLAN.lydite > "$ici/preuve.txt" 2>&1"#,
    "else",
    "mkdir -p sortie",
    r#"cp "$TMPDIR/entree.jsonl" "sortie/$bac.txt""#,
    "fi",
    r#"cat "$ici/fin.jsonl""#,
    "exit 0",
];

/// Le faux srt : il saute `--settings <fichier>`, puis joue la preuve ; sous Windows, `true`, l'épreuve du mur, sort
/// en 0.
const FAUX_SRT: &[&str] = if cfg!(windows) {
    &["@echo off", "rem Le faux srt des essais.", r#"if "%~5"=="true" exit /b 0"#, "%~5", "exit /b %errorlevel%"]
} else {
    &["#!/bin/sh", "# Le faux srt des essais.", "shift 2", r#"exec "$@""#]
};

/// Écrit ces lignes en script à ce chemin, dans les fins de ligne du système, puis le rend exécutable : c'est Lydite
/// qui le lance, pas le test.
fn script(chemin: &Path, lignes: &[&str]) {
    let fin = if cfg!(windows) { "\r\n" } else { "\n" };
    fs::write(chemin, lignes.iter().map(|ligne| format!("{ligne}{fin}")).collect::<String>()).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(chemin, fs::Permissions::from_mode(0o755)).unwrap();
    }
}

/// Joue git dans ce dossier, avec une identité de passage, et rend sa sortie, rognée.
fn git(dir: &Path, args: &[&str]) -> String {
    let identite = ["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"];
    let sortie = Command::new("git").current_dir(dir).args(identite).args(args).output().unwrap();
    assert!(sortie.status.success(), "git {args:?} : {}", String::from_utf8_lossy(&sortie.stderr));
    String::from_utf8_lossy(&sortie.stdout).trim().to_string()
}

/// Une chaîne JSON, guillemets compris : le guillemet et la barre inverse s'échappent.
fn json_chaine(texte: &str) -> String {
    format!("\"{}\"", texte.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Le dossier en règle de permission de Claude Code : `//` puis le chemin absolu en forme POSIX.
fn regle_du_dossier(dossier: &Path) -> String {
    let chemin = dossier.to_str().expect("un dossier d'essai en UTF-8");
    if cfg!(windows) {
        format!("//{}{}", chemin[..1].to_ascii_lowercase(), chemin[2..].replace('\\', "/"))
    } else {
        format!("/{chemin}")
    }
}

/// Ce qu'une commande a rendu, pour le message d'un échec.
fn dit(sortie: &Output) -> String {
    let (sortant, erreur) = (String::from_utf8_lossy(&sortie.stdout), String::from_utf8_lossy(&sortie.stderr));
    format!("code {:?}\nstdout : {sortant}\nstderr : {erreur}", sortie.status.code())
}

/// Le plan juste : a, puis b, qui partage `sortie/` avec elle et passe donc après elle.
fn plan_juste() -> String {
    let mut plan = format!("plan 1\nobjectif : {OBJECTIF}\npreuve : {VERIFIER}\n");
    for (id, objectif) in [("a", "Ecrire un fichier sous sortie"), ("b", "Ecrire un autre fichier sous sortie")] {
        plan.push_str(&format!("\ntache {id}\nfichiers : sortie/\nmodele : haiku\n    {objectif}\n"));
    }
    plan
}

/// Un essai : un dépôt git jetable avec un commit, un dossier de Lydite jetable, et la fausse claude, que le profil
/// accepté `essai` nomme.
struct Essai {
    racine: PathBuf,
    depot: PathBuf,
    dossier: PathBuf,
    main: PathBuf,
}

impl Essai {
    fn nouveau(nom: &str) -> Essai {
        let racine = neuf(nom);
        let (depot, main) = (racine.join("depot"), racine.join("main"));
        fs::create_dir(&depot).unwrap();
        fs::create_dir(&main).unwrap();
        git(&depot, &["init", "-q"]);
        git(&depot, &["commit", "-q", "--allow-empty", "-m", "init"]);
        let essai = Essai { dossier: racine.join("lydite"), racine, depot, main };
        script(&essai.fausse_claude(), if cfg!(windows) { FAUSSE_WINDOWS } else { FAUSSE_UNIX });
        script(&essai.srt(), FAUX_SRT);
        essai.accepter_le_profil();
        essai.poser_les_reponses();
        essai
    }

    fn fausse_claude(&self) -> PathBuf {
        self.main.join(if cfg!(windows) { "fausse-claude.cmd" } else { "fausse-claude.sh" })
    }

    fn srt(&self) -> PathBuf {
        self.racine.join(if cfg!(windows) { "faux-srt.cmd" } else { "faux-srt.sh" })
    }

    /// Le profil `essai` : la fausse claude, `haiku` partout, le mur exigé ; puis son acceptation.
    fn accepter_le_profil(&self) {
        let texte = format!(
            "sorte = claude\nprogramme = {}\nmodele = haiku\nrelance = haiku\ndecoupeur = haiku\nrelecteur = haiku\n\
             mur = exige\ndelai_main = 120\ndelai_preuve = 60\n",
            self.fausse_claude().display()
        );
        fs::create_dir_all(self.dossier.join("profils")).unwrap();
        fs::write(self.dossier.join("profils").join("essai.profil"), texte).unwrap();
        let sortie = self.kraken().args(["accepter", "essai"]).output().unwrap();
        assert_eq!(sortie.status.code(), Some(0), "{}", dit(&sortie));
    }

    /// Ce que la fausse claude répond à toute main : les quatre réponses de contrôle, puis l'ouverture et un résultat
    /// vert.
    fn poser_les_reponses(&self) {
        let mut allow: Vec<String> = ["Skill", "Workflow", "ExitPlanMode"].map(String::from).into();
        for pretee in [PREUVE, VERIFIER] {
            allow.extend([format!("Bash({pretee})"), format!("PowerShell({pretee})")]);
        }
        let regle = regle_du_dossier(&self.dossier);
        let mut deny: Vec<String> = FERMES.map(String::from).into();
        deny.extend([format!("Edit({regle}/fil.jsonl)"), format!("Edit({regle}/profils/**)")]);
        deny.extend(["Read", "Edit"].map(|outil| format!("{outil}({regle}/srt-*.json)")));
        for leurre in [self.racine.join("config"), self.racine.join("personnel").join(".claude")] {
            let regle = regle_du_dossier(&leurre);
            deny.extend(["Read", "Edit"].map(|outil| format!("{outil}({regle}/.credentials.json)")));
        }
        let commun = git(&self.depot, &["rev-parse", "--path-format=absolute", "--git-common-dir"]);
        deny.push(format!("Edit({}/**)", regle_du_dossier(Path::new(&commun))));
        deny.extend(
            ["Bash(git commit:*)", "Bash(git commit *)", "PowerShell(git commit:*)", "PowerShell(git commit *)"]
                .map(String::from),
        );
        // Ce qui est protégé de toute main : la fausse claude met le bac de la main à la place de `@BAC@`.
        deny.push("Edit(@BAC@/.agents/skills/**)".into());
        deny.extend(protegees::d_office());
        let vues: Vec<String> = [("allow", &allow), ("deny", &deny)]
            .iter()
            .flat_map(|(comportement, regles)| {
                regles.iter().map(move |regle| {
                    format!(r#"{{"behavior":"{comportement}","source":"flagSettings","rule":{}}}"#, json_chaine(regle))
                })
            })
            .collect();
        let regles = format!(
            concat!(
                r#"{{"type":"control_response","response":{{"subtype":"success","request_id":"list_permission_rules""#,
                r#","response":{{"state":{{"rules":[{}]}}}}}}}}"#,
            ),
            vues.join(",")
        );
        let reglages = GET_SETTINGS
            .replace("@DOSSIER@", &json_chaine(&self.dossier.to_string_lossy()))
            .replace("@CONFIG@", &json_chaine(&self.racine.join("config").to_string_lossy()));
        let controle = [reglages.as_str(), &regles, GET_HOOKS_LISTING, GET_SANDBOX_DIALOG].join("\n") + "\n";
        fs::write(self.main.join("controle.jsonl"), controle).unwrap();
        fs::write(self.main.join("fin.jsonl"), format!("{OUVERTURE}\n{RESULTAT}\n")).unwrap();
    }

    /// `lydite`, sans qu'aucune vraie main ni aucun vrai `gh` ne puisse partir, ni rien de l'humain ne soit lu.
    fn kraken(&self) -> Command {
        let mut commande = kraken();
        let personnel = self.racine.join("personnel");
        commande
            .current_dir(&self.racine)
            .env("LYDITE_DOSSIER", &self.dossier)
            .env("LYDITE_CLAUDE", self.racine.join("claude-absent"))
            .env("LYDITE_SRT", self.srt())
            .env("LYDITE_GH", self.racine.join("gh-absent"))
            .env("USERPROFILE", &personnel)
            .env("HOME", personnel)
            .env("CLAUDE_CONFIG_DIR", self.racine.join("config"))
            .env_remove("CARGO_HOME");
        commande
    }

    /// Le plan que le découpeur écrit.
    fn poser(&self, texte: &str) {
        fs::write(self.main.join("plan-1.lydite"), texte).unwrap();
    }

    /// `lydite lancer essai OBJECTIF --decouper --verifier VERIFIER --depot <depot>`.
    fn lancer(&self) -> Output {
        let mut commande = self.kraken();
        commande.args(["lancer", "essai", OBJECTIF, "--decouper", "--verifier", VERIFIER, "--depot"]);
        commande.arg(&self.depot).output().unwrap()
    }
}

#[test]
fn un_savoir_faire_ordinaire_n_arrete_pas_la_vague_se_dit_une_fois_et_n_atteint_aucune_main() {
    let essai = Essai::nouveau("ordinaire");
    essai.poser(&plan_juste());
    // Le premier suit le format ouvert des skills, `license` comprise ; le second est une leçon de Lydite.
    let ordinaire = "---\nname: des\ndescription: Lancer un dé.\nlicense: MIT\n---\n\nLance un dé.\n";
    let lecon = "---\nname: juste\ndescription: Une règle.\n---\n\n## What happened\nA.\n\n## Why\nB.\n\n\
                 ## How it is checked\nC.\n\n## Pitfall\nD.\n\n## Files\n\n## Falls when\nE.\n";
    for (nom, contenu) in [("des", ordinaire), ("juste", lecon)] {
        let dossier = essai.depot.join(".agents").join("skills").join(nom);
        fs::create_dir_all(&dossier).unwrap();
        fs::write(dossier.join("SKILL.md"), contenu).unwrap();
    }
    git(&essai.depot, &["add", "-A"]);
    git(&essai.depot, &["commit", "-q", "-m", "skills"]);
    let sortie = essai.lancer();
    assert_eq!(sortie.status.code(), Some(0), "{}", dit(&sortie));
    // Dit une fois, quoique le découpeur et la vague de son plan lisent chacun la base ; une fois aussi sans découpeur.
    let plan = essai.racine.join("plan.txt");
    fs::write(&plan, plan_juste()).unwrap();
    let mut sans_decoupeur = essai.kraken();
    sans_decoupeur.args(["lancer", "essai", "--plan"]).arg(&plan).arg("--depot").arg(&essai.depot);
    for sortie in [sortie, sans_decoupeur.output().unwrap()] {
        let erreur = String::from_utf8_lossy(&sortie.stderr);
        assert_eq!(erreur.lines().filter(|ligne| *ligne == DITE).count(), 1, "{erreur}");
    }
    // Tout ce que Lydite a gardé de ce que ses mains ont reçu : la leçon, et rien du savoir-faire.
    let recu: String = fs::read_dir(essai.dossier.join("consignes"))
        .unwrap()
        .map(|entree| fs::read_to_string(entree.unwrap().path()).unwrap())
        .collect();
    assert!(recu.contains("\nname: juste\n") && recu.contains("\n- juste: Une règle.\n"), "{recu}");
    assert!(!recu.contains("Lancer un dé.") && !recu.contains("Lance un dé."), "{recu}");
    // Une leçon trop lourde, dont le premier titre vient après le 4096e octet, n'est pas ordinaire : elle refuse la
    // vague.
    let lourde = lecon.replace("Une règle.", &"x".repeat(5000));
    fs::write(essai.depot.join(".agents/skills/juste/SKILL.md"), lourde).unwrap();
    git(&essai.depot, &["commit", "-q", "-a", "-m", "lourde"]);
    let mut lourd = essai.kraken();
    lourd.args(["lancer", "essai", "--plan"]).arg(&plan).arg("--depot").arg(&essai.depot);
    assert_eq!(refus(&mut lourd), "lydite : 6031 lancer.lecon_mal_formee");
    let _ = fs::remove_dir_all(&essai.racine);
}
