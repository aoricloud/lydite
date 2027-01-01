//! La relecture, jouée sur le binaire lui-même : `lydite remarques <fichier>` seul, puis `lydite lancer <profil> --plan
//! <fichier>` d'un plan dont une tâche est critique. Chaque essai lance `kraken` sur un dépôt git jetable qui a un
//! commit, avec un dossier de Kraken jetable hors de lui et une fausse `claude` que le profil d'essai nomme :
//! `fausse-claude.cmd` sous Windows, `fausse-claude.sh` ailleurs. C'est Kraken qui la lance. Elle parle en stream-json
//! : elle prend son modèle au quinzième argument de sa ligne de commande (celui qui suit `--model`), répond aux quatre
//! demandes de contrôle par `controle-<modele>.jsonl`, recopie son entrée dans son dossier temporaire, puis :
//!
//! - si sa consigne commence la correction (`Corrige au plus petit`), elle garde sa consigne dans `correction.txt` et
//!   son environnement dans `env-correction.txt`, et écrit `sortie/correction.txt` dans son bac ;
//! - si sa consigne nomme `REMARQUES.lydite`, elle est le relecteur, à son lancement `n` (1, puis 2 une fois posée la
//!   marque `relecteur-1` : la relance du premier relecteur, ou le second relecteur, celui de la tête de la
//!   correction, après un premier pris à sa première tentative) : elle garde son `PATH` dans
//!   `path-relecteur-<n>.txt`, son environnement dans `env-relecteur-<n>.txt`, et le `DIFF.lydite` de son bac dans
//!   `diff-<n>.txt` (et son `PREUVE.lydite` dans `preuve-lydite-<n>.txt`), copie `remarques-<n>.lydite` en
//!   `REMARQUES.lydite` à la racine de son bac, puis joue elle-même
//!   `lydite remarques REMARQUES.lydite`, que son `PATH` doit trouver, et en garde la sortie dans `preuve-<n>.txt` et
//!   le code dans `code-<n>.txt` ;
//! - sinon, elle est la main d'une tâche : elle garde son environnement dans `env-<bac>.txt`, et écrit sa consigne dans
//!   `sortie/<bac>.txt` de son bac si elle dit « critique », dans `autre/<bac>.txt` sinon.
//!
//! Elle finit par l'ouverture et le résultat de `fin.jsonl`. Tout ce qu'elle garde est à côté d'elle. Le profil d'essai
//! exige le mur, donne `haiku` aux tâches, `sonnet` à la relance, et `opus` au relecteur : trois modèles, trois
//! fichiers de contrôle, dont la liste des règles porte celles de toute main. Aucun test ne pose de variable dans son
//! propre processus (l'environnement va à l'enfant seul, par `Command::env`), ne lance un vrai `claude` ou un vrai
//! `gh`, ni ne cherche à sortir d'un bac.

#[path = "bancs/protegees.rs"]
mod protegees;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// L'API d'un fournisseur d'essai, et son hôte, que le fil note : ni la fausse claude ni aucun test ne la joint.
const API: &str = "https://api.exemple.test/anthropic";
const HOTE: &str = "api.exemple.test";

/// La variable d'environnement qui tient la clé du fournisseur d'essai, et cette clé : un leurre que Lydite ne doit
/// écrire nulle part.
const VARIABLE: &str = "LYDITE_ESSAI_CLE";
const LEURRE: &str = "leurre-de-la-cle-7c2e";

/// Ce que l'humain a chez lui du côté d'Anthropic : son jeton, sa clé et son URL, sur Lydite seul.
const HUMAIN: [(&str, &str); 3] = [
    ("ANTHROPIC_AUTH_TOKEN", "jeton-de-l-humain"),
    ("ANTHROPIC_API_KEY", "cle-de-l-humain"),
    ("ANTHROPIC_BASE_URL", "https://humain.exemple.test"),
];

/// La preuve de la vague, que Kraken prête aux mains des tâches et de la correction, et celle qu'il prête au relecteur.
const VERIFIER: &str = "git status";
const PREUVE: &str = "lydite remarques REMARQUES.lydite";

/// Le plan des essais : a, critique, écrit sous `sortie/` ; b, qui ne l'est pas, sous `autre/`.
const PLAN: &str = "plan 1\nobjectif : Ecrire deux fichiers\npreuve : git status\n\n\
                    tache a\nfichiers : sortie/\ncritique : oui\n    Ecrire le fichier critique\n\n\
                    tache b\nfichiers : autre/\n    Ecrire l'autre fichier\n";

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

// Les lignes de Claude Code relevées le 1/11, réduites aux champs que Kraken lit, pour un mur exigé et actif, sans
// réseau. `MODELE` est le modèle de la main.
const GET_SETTINGS: &str = concat!(
    r#"{"type":"control_response","response":{"subtype":"success","request_id":"get_settings","response":{"applied":"#,
    r#"{"model":"MODELE"},"effective":{"disableAllHooks":true,"autoMemoryEnabled":false,"sandbox":{"enabled":true,"f"#,
    r#"ailIfUnavailable":true,"allowUnsandboxedCommands":false,"filesystem":{"denyRead":["~/",@DOSSIER@,@CONFIG@]},"#,
    r#""network":{"allowedDomains":[],"strictAllowlist":true"#,
    r#"},"credentials":{"envVars":[{"name":"ANTHROPIC_API_KEY","mode":"deny"},"#,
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

/// La fausse claude de Windows. Que de l'ASCII : la coquille lit le script dans la page de code du système. Aucun bloc
/// entre parenthèses : un `PATH` qui porte une parenthèse les fermerait. Le modèle est le quinzième argument : il est
/// `%9` après six `shift`.
const FAUSSE_WINDOWS: &[&str] = &[
    "@echo off",
    "rem La fausse claude des essais de la relecture.",
    r#"set "ici=%~dp0""#,
    "for %%I in (.) do set bac=%%~nxI",
    "shift",
    "shift",
    "shift",
    "shift",
    "shift",
    "shift",
    "set modele=%9",
    // La règle des leçons nomme le bac de la main : `@BAC@` y est remplacé par sa règle.
    // PowerShell rend le dossier courant en nom long, la règle de Lydite le garde tel quel : `%CD%` aussi.
    r#"set "bac_cd=%CD%""#,
    concat!(
        r#"powershell -NoProfile -Command "$p=$env:bac_cd; "#,
        r#"$r='//'+$p.Substring(0,1).ToLower()+$p.Substring(2).Replace('\','/'); "#,
        r#"[Console]::Out.Write((Get-Content -Raw '%ici%controle-%modele%.jsonl').Replace('@BAC@',$r))""#,
    ),
    r#"findstr "^" > "%TEMP%\entree.jsonl""#,
    r#"findstr /l /c:"Corrige au plus petit" "%TEMP%\entree.jsonl" > nul"#,
    "if not errorlevel 1 goto correction",
    r#"findstr /l /c:"REMARQUES.lydite" "%TEMP%\entree.jsonl" > nul"#,
    "if not errorlevel 1 goto relecteur",
    "set dossier=autre",
    r#"findstr /l /c:"critique" "%TEMP%\entree.jsonl" > nul"#,
    "if not errorlevel 1 set dossier=sortie",
    r#"set > "%ici%env-%bac%.txt""#,
    "if not exist %dossier% mkdir %dossier%",
    r#"copy /y "%TEMP%\entree.jsonl" "%dossier%\%bac%.txt" > nul"#,
    "goto fin",
    ":correction",
    r#"copy /y "%TEMP%\entree.jsonl" "%ici%correction.txt" > nul"#,
    r#"set > "%ici%env-correction.txt""#,
    "if not exist sortie mkdir sortie",
    r#"echo corrige> sortie\correction.txt"#,
    "goto fin",
    ":relecteur",
    "set n=1",
    r#"if exist "%ici%relecteur-1" set n=2"#,
    r#"type nul > "%ici%relecteur-%n%""#,
    r#"set PATH > "%ici%path-relecteur-%n%.txt""#,
    r#"set > "%ici%env-relecteur-%n%.txt""#,
    r#"if exist DIFF.lydite copy /y DIFF.lydite "%ici%diff-%n%.txt" > nul"#,
    r#"if exist PREUVE.lydite copy /y PREUVE.lydite "%ici%preuve-lydite-%n%.txt" > nul"#,
    r#"if exist "%ici%remarques-%n%.lydite" copy /y "%ici%remarques-%n%.lydite" REMARQUES.lydite > nul"#,
    r#"lydite remarques REMARQUES.lydite > "%ici%preuve-%n%.txt" 2>&1"#,
    // La redirection d'abord : `echo 0> f` redirigerait l'entrée, et écrirait l'état d'echo sur la sortie.
    r#">"%ici%code-%n%.txt" echo %errorlevel%"#,
    ":fin",
    r#"type "%ici%fin.jsonl""#,
    "exit /b 0",
];

/// La fausse claude des autres systèmes : le modèle est le quinzième argument.
const FAUSSE_UNIX: &[&str] = &[
    "#!/bin/sh",
    "# La fausse claude des essais de la relecture.",
    r#"ici=$(dirname "$0")"#,
    r#"bac=$(basename "$(pwd)")"#,
    "shift 14",
    r#"modele="$1""#,
    // La règle des leçons nomme le bac de la main : `@BAC@` y est remplacé par sa règle.
    r#"sed "s|@BAC@|/$(pwd)|g" "$ici/controle-$modele.jsonl""#,
    r#"cat > "$TMPDIR/entree.jsonl""#,
    r#"if grep -q 'Corrige au plus petit' "$TMPDIR/entree.jsonl"; then"#,
    r#"cp "$TMPDIR/entree.jsonl" "$ici/correction.txt""#,
    r#"env > "$ici/env-correction.txt""#,
    "mkdir -p sortie",
    "echo corrige > sortie/correction.txt",
    r#"elif grep -q 'REMARQUES\.lydite' "$TMPDIR/entree.jsonl"; then"#,
    "n=1",
    r#"if [ -f "$ici/relecteur-1" ]; then n=2; fi"#,
    r#": > "$ici/relecteur-$n""#,
    r#"printf 'PATH=%s\n' "$PATH" > "$ici/path-relecteur-$n.txt""#,
    r#"env > "$ici/env-relecteur-$n.txt""#,
    r#"if [ -f DIFF.lydite ]; then cp DIFF.lydite "$ici/diff-$n.txt"; fi"#,
    r#"if [ -f PREUVE.lydite ]; then cp PREUVE.lydite "$ici/preuve-lydite-$n.txt"; fi"#,
    r#"if [ -f "$ici/remarques-$n.lydite" ]; then cp "$ici/remarques-$n.lydite" REMARQUES.lydite; fi"#,
    r#"lydite remarques REMARQUES.lydite > "$ici/preuve-$n.txt" 2>&1"#,
    r#"echo $? > "$ici/code-$n.txt""#,
    "else",
    "dossier=autre",
    r#"if grep -q 'critique' "$TMPDIR/entree.jsonl"; then dossier=sortie; fi"#,
    r#"env > "$ici/env-$bac.txt""#,
    r#"mkdir -p "$dossier""#,
    r#"cp "$TMPDIR/entree.jsonl" "$dossier/$bac.txt""#,
    "fi",
    r#"cat "$ici/fin.jsonl""#,
    "exit 0",
];

/// Le faux srt de Windows, que `LYDITE_SRT` nomme : il saute `--settings <fichier>`, puis joue la preuve de `sh -c
/// <preuve>` par la coquille de Windows, où `sh` peut manquer, et `true`, l'épreuve du mur, sort en 0.
const FAUX_SRT_WINDOWS: &[&str] =
    &["@echo off", "rem Le faux srt des essais.", r#"if "%~5"=="true" exit /b 0"#, "%~5", "exit /b %errorlevel%"];

/// Le faux srt des autres systèmes : il saute `--settings <fichier>`, puis joue `sh -c <preuve>`.
const FAUX_SRT_UNIX: &[&str] = &["#!/bin/sh", "# Le faux srt des essais.", "shift 2", r#"exec "$@""#];

/// Un dossier neuf et vide, à ce test, dans le dossier temporaire du système.
fn neuf(nom: &str) -> PathBuf {
    // Un nom court : Claude Code met ses sockets de pont dans son dossier temporaire (`<dossier
    // temporaire>/claude-http-<16 hex>.sock`), et un chemin de socket tient en 107 octets.
    let dir = std::env::temp_dir().join(format!("kr-{nom}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir(&dir).unwrap();
    dir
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

/// Le dossier en règle de permission de Claude Code, écrit ici à la main : `//` puis le chemin absolu en forme POSIX,
/// `C:\x` donnant `//c/x` sous Windows et `/x` donnant `//x` ailleurs.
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

/// Le texte d'un fichier de remarques : ces lignes, chacune finie par `\n`.
fn texte(lignes: &[&str]) -> String {
    lignes.iter().map(|ligne| format!("{ligne}\n")).collect()
}

/// Des remarques justes, dont une bloquante.
fn remarques_justes() -> String {
    texte(&[
        "remarques 2",
        "",
        "remarque 1",
        "fichier : sortie/a.txt",
        "ligne : 3",
        "bloquante : oui",
        "    Le test ne peut pas echouer.",
        "    Ajouter une assertion.",
        "",
        "remarque 2",
        "fichier : sortie/a.txt",
        "bloquante : non",
        "    Un nom peu clair.",
        "",
        "rejoue",
        "    La preuve de la vague est verte.",
        "",
        "non rejoue",
        "    Le réseau n'est pas joué.",
    ])
}

/// Des remarques sans remarque, leurs deux blocs seuls : celles du second relecteur, qui relit la tête de la
/// correction.
fn sans_remarque() -> String {
    texte(&["remarques 2", "", "rejoue", "    Vert.", "", "non rejoue", "    Rien."])
}

/// Une seule remarque, non bloquante : celle d'un second relecteur, qui laisse la tête de la correction partir.
fn une_remarque_simple() -> String {
    let remarque = ["remarque 1", "fichier : sortie/correction.txt", "bloquante : non", "    Un mot de trop.", ""];
    sans_remarque().replacen("\nrejoue\n", &format!("\n{}rejoue\n", texte(&remarque)), 1)
}

/// La valeur du `PATH` que la fausse claude a gardée : la ligne `PATH=<valeur>`, le nom en toute casse.
fn path_garde(fichier: &Path) -> String {
    let octets = fs::read(fichier).unwrap_or_else(|e| panic!("{} : {e}", fichier.display()));
    let texte = String::from_utf8_lossy(&octets);
    let ligne = texte.lines().find(|ligne| ligne.get(..5).is_some_and(|nom| nom.eq_ignore_ascii_case("PATH=")));
    ligne.map(|ligne| ligne[5..].to_string()).unwrap_or_else(|| panic!("aucun PATH dans {texte}"))
}

/// Les lignes du fil qui sont de ce type, dans l'ordre du fil.
fn lignes_de<'a>(fil: &'a str, genre: &str) -> Vec<&'a str> {
    let type_ = format!(r#""type":"{genre}""#);
    fil.lines().filter(|ligne| ligne.contains(&type_)).collect()
}

/// Les ids des vagues que le fil ouvre, dans l'ordre.
fn vagues(fil: &str) -> Vec<String> {
    let id = |ligne: &str| {
        let debut = ligne.find(r#""vague":""#).expect("une ouverture nomme sa vague") + 9;
        ligne[debut..].split('"').next().unwrap().to_string()
    };
    lignes_de(fil, "vague.ouverte").into_iter().map(id).collect()
}

/// Un essai : un dépôt git jetable avec un commit, un dossier de Kraken jetable, et la fausse claude, que le profil
/// accepté `essai` nomme, ce qu'elle répond et ce qu'elle garde.
struct Essai {
    racine: PathBuf,
    depot: PathBuf,
    dossier: PathBuf,
    main: PathBuf,
}

impl Essai {
    /// Un essai dont le profil dit `relecteur = <relecteur>`, ou ne dit rien du relecteur s'il n'en donne pas.
    fn nouveau(nom: &str, relecteur: Option<&str>) -> Essai {
        let racine = neuf(nom);
        let (depot, main) = (racine.join("depot"), racine.join("main"));
        fs::create_dir(&depot).unwrap();
        fs::create_dir(&main).unwrap();
        git(&depot, &["init", "-q"]);
        git(&depot, &["commit", "-q", "--allow-empty", "-m", "init"]);
        let essai = Essai { dossier: racine.join("lydite"), racine, depot, main };
        essai.poser_la_fausse_claude();
        essai.accepter_le_profil(relecteur);
        essai.poser_les_reponses();
        fs::write(essai.racine.join("plan.lydite"), PLAN).unwrap();
        essai
    }

    /// La fausse claude, écrite puis rendue exécutable : c'est Kraken qui la lance, pas le test. Puis, de même, le faux
    /// srt, à la racine de l'essai.
    fn poser_la_fausse_claude(&self) {
        let (nom, lignes, srt, fin) = if cfg!(windows) {
            ("fausse-claude.cmd", FAUSSE_WINDOWS, FAUX_SRT_WINDOWS, "\r\n")
        } else {
            ("fausse-claude.sh", FAUSSE_UNIX, FAUX_SRT_UNIX, "\n")
        };
        for (script, lignes) in [(self.main.join(nom), lignes), (self.faux_srt(), srt)] {
            fs::write(&script, lignes.iter().map(|ligne| format!("{ligne}{fin}")).collect::<String>()).unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
            }
        }
    }

    /// Le faux srt de l'essai, que `kraken` nomme en `LYDITE_SRT` : sous le mur exigé, Kraken rejoue toute preuve par
    /// lui.
    fn faux_srt(&self) -> PathBuf {
        self.racine.join(if cfg!(windows) { "faux-srt.cmd" } else { "faux-srt.sh" })
    }

    /// Le profil `essai` : la fausse claude, `haiku` aux tâches, `sonnet` à la relance (donc à la correction), le
    /// modèle qu'on donne au relecteur ou, sans lui, le défaut du profil (`opus`), le mur exigé ; puis son acceptation.
    fn accepter_le_profil(&self, relecteur: Option<&str>) {
        let fausse = self.main.join(if cfg!(windows) { "fausse-claude.cmd" } else { "fausse-claude.sh" });
        let relecteur = relecteur.map(|modele| format!("relecteur = {modele}\n")).unwrap_or_default();
        let texte = format!(
            "sorte = claude\nprogramme = {}\nmodele = haiku\nrelance = sonnet\n{relecteur}mur = exige\n\
             delai_main = 120\ndelai_preuve = 60\n",
            fausse.display()
        );
        fs::create_dir_all(self.dossier.join("profils")).unwrap();
        fs::write(self.dossier.join("profils").join("essai.profil"), texte).unwrap();
        let sortie = self.kraken().args(["accepter", "essai"]).output().unwrap();
        assert_eq!(sortie.status.code(), Some(0), "{}", dit(&sortie));
    }

    /// Le profil `essai` avec `plus` en dernières lignes, accepté de nouveau ; et la fausse claude dit désormais
    /// `applied.effort` à l'effort donné pour les mains de chaque modèle donné, comme Claude Code qui a pris
    /// `--effort`.
    fn poser_les_efforts(&self, plus: &str, appliques: &[(&str, &str)]) {
        let chemin = self.dossier.join("profils").join("essai.profil");
        let texte = fs::read_to_string(&chemin).unwrap();
        fs::write(&chemin, format!("{texte}{plus}")).unwrap();
        let sortie = self.kraken().args(["accepter", "essai"]).output().unwrap();
        assert_eq!(sortie.status.code(), Some(0), "{}", dit(&sortie));
        for (modele, effort) in appliques {
            let controle = self.main.join(format!("controle-{modele}.jsonl"));
            let dit_modele = format!(r#"{{"model":"{modele}"}}"#);
            let lu = fs::read_to_string(&controle).unwrap();
            assert!(lu.contains(&dit_modele), "{lu}");
            let applique = format!(r#"{{"model":"{modele}","effort":"{effort}"}}"#);
            fs::write(&controle, lu.replace(&dit_modele, &applique)).unwrap();
        }
    }

    /// Ce que la fausse claude répond à toute main : les quatre réponses de contrôle, au modèle de la main (un fichier
    /// par modèle), dont la liste des règles porte celles de toutes les mains, puis l'ouverture et un résultat vert.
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
        for modele in ["haiku", "sonnet", "opus", "claude-opus-5-5"] {
            let reglages = GET_SETTINGS
                .replace("@DOSSIER@", &json_chaine(&self.dossier.to_string_lossy()))
                .replace("@CONFIG@", &json_chaine(&self.racine.join("config").to_string_lossy()))
                .replace("MODELE", modele);
            let controle = [reglages.as_str(), &regles, GET_HOOKS_LISTING, GET_SANDBOX_DIALOG].join("\n") + "\n";
            fs::write(self.main.join(format!("controle-{modele}.jsonl")), controle).unwrap();
        }
        fs::write(self.main.join("fin.jsonl"), format!("{OUVERTURE}\n{RESULTAT}\n")).unwrap();
    }

    /// `kraken`, prêt à lancer sans qu'aucune vraie main ne puisse partir ni rien de l'humain ne soit lu : le dossier
    /// de Kraken, un `claude` qui n'existe pas pour le profil intégré, le faux srt, et les leurres du dossier personnel
    /// et de `CLAUDE_CONFIG_DIR`, jamais créés.
    fn kraken(&self) -> Command {
        let mut commande = Command::new(env!("CARGO_BIN_EXE_lydite"));
        let personnel = self.racine.join("personnel");
        commande
            .current_dir(&self.racine)
            .env("LYDITE_DOSSIER", &self.dossier)
            .env("LYDITE_CLAUDE", self.racine.join("claude-absent"))
            .env("LYDITE_SRT", self.faux_srt())
            .env("USERPROFILE", &personnel)
            .env("HOME", personnel)
            .env("CLAUDE_CONFIG_DIR", self.racine.join("config"))
            // Le dossier de configuration de gh de l'humain, ou de la CI, ne change pas les réglages attendus, ni le
            // dossier de cargo (`CARGO_HOME`, que rustup pose) et le jeton qu'il peut garder.
            .env_remove("GH_CONFIG_DIR")
            .env_remove("XDG_CONFIG_HOME")
            .env_remove("CARGO_HOME");
        commande
    }

    /// Les remarques que la fausse claude pose à sa tentative `n` de relecteur.
    fn remarques(&self, n: usize, texte: &str) {
        fs::write(self.main.join(format!("remarques-{n}.lydite")), texte).unwrap();
    }

    /// `lydite lancer essai --plan plan.lydite --depot <depot>`.
    fn lancer(&self) -> Output {
        let mut commande = self.kraken();
        commande.args(["lancer", "essai", "--plan"]).arg(self.racine.join("plan.lydite")).arg("--depot");
        commande.arg(&self.depot).output().unwrap()
    }

    /// Le fil du dossier de Kraken.
    fn fil(&self) -> String {
        fs::read_to_string(self.dossier.join("fil.jsonl")).unwrap()
    }

    /// Ce que la fausse claude a gardé à côté d'elle, en fins de ligne `\n`.
    fn garde(&self, nom: &str) -> String {
        let octets = fs::read(self.main.join(nom)).unwrap_or_else(|e| panic!("{nom} : {e}"));
        String::from_utf8_lossy(&octets).replace("\r\n", "\n")
    }

    /// `lydite etat`.
    fn etat(&self) -> Output {
        self.kraken().arg("etat").output().unwrap()
    }

    /// L'environnement que la fausse claude a gardé dans ce fichier, les noms en majuscules : sous Windows, ils ne
    /// tiennent pas à la casse.
    fn variables(&self, nom: &str) -> BTreeMap<String, String> {
        let garde = self.garde(nom);
        let paires = garde.lines().filter_map(|ligne| ligne.split_once('='));
        paires.map(|(nom, valeur)| (nom.to_ascii_uppercase(), valeur.to_string())).collect()
    }
}

/// Aucun fichier de ce dossier, à toute profondeur, ne porte ce texte.
fn rien_n_ecrit(dossier: &Path, texte: &str) {
    for entree in fs::read_dir(dossier).unwrap() {
        let chemin = entree.unwrap().path();
        if chemin.is_dir() {
            rien_n_ecrit(&chemin, texte);
        } else if let Ok(octets) = fs::read(&chemin) {
            assert!(!String::from_utf8_lossy(&octets).contains(texte), "{} porte « {texte} »", chemin.display());
        }
    }
}

/// Un fichier de remarques sur le disque, dans un dossier neuf, que `lydite remarques` lit.
fn remarques_sur_disque(nom: &str, octets: &[u8]) -> (PathBuf, PathBuf) {
    let dir = neuf(nom);
    let fichier = dir.join("REMARQUES.lydite");
    fs::write(&fichier, octets).unwrap();
    (dir, fichier)
}

#[test]
fn kraken_remarques_sort_en_0_sur_un_fichier_juste_et_ne_fait_rien_d_autre() {
    let sans_remarque = b"remarques 2\n\nrejoue\n    Rien de rejoue.\n\nnon rejoue\n    Rien.\n".to_vec();
    for (nom, octets) in [("juste", remarques_justes().into_bytes()), ("vide", sans_remarque.clone())] {
        let (dir, fichier) = remarques_sur_disque(&format!("remarques-{nom}"), &octets);
        let sortie = Command::new(env!("CARGO_BIN_EXE_lydite")).arg("remarques").arg(&fichier).output().unwrap();
        assert_eq!(sortie.status.code(), Some(0), "{nom} : {}", dit(&sortie));
        assert!(sortie.stdout.is_empty() && sortie.stderr.is_empty(), "rien d'autre qu'un code : {}", dit(&sortie));
        // Il lit, il n'écrit pas : le dossier ne porte que le fichier.
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        assert_eq!(fs::read(&fichier).unwrap(), octets);
        let _ = fs::remove_dir_all(&dir);
    }
    // Un chemin relatif part du dossier courant.
    let (dir, _) = remarques_sur_disque("remarques-relatif", &sans_remarque);
    let sortie = Command::new(env!("CARGO_BIN_EXE_lydite"))
        .current_dir(&dir)
        .args(["remarques", "REMARQUES.lydite"])
        .output()
        .unwrap();
    assert_eq!(sortie.status.code(), Some(0), "{}", dit(&sortie));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn kraken_remarques_sort_en_2_sur_un_refus_de_quatre_lignes_sans_panique() {
    let (juste, trop) = (remarques_justes(), vec![b'x'; 1_000_001]);
    let cas: Vec<(&str, Vec<u8>, &str)> = vec![
        ("vide", Vec::new(), "7015 vague.remarques_illisibles"),
        ("plan", b"plan 1\n".to_vec(), "7015 vague.remarques_illisibles"),
        ("forme-1", b"remarques 1\n".to_vec(), "7015 vague.remarques_illisibles"),
        ("forme-zero", b"remarques 0\n".to_vec(), "7015 vague.remarques_illisibles"),
        ("bloc-sous-1", b"remarques 1\nrejoue\n    a\n".to_vec(), "7015 vague.remarques_illisibles"),
        ("sans-texte", b"remarques 1\nremarque 1\nfichier : a\nbloquante : oui\n".to_vec(), "7015"),
        ("hors-numero", juste.replace("remarque 2", "remarque 3").into_bytes(), "7015"),
        ("hors-ordre", juste.replace("ligne : 3\nbloquante : oui", "bloquante : oui\nligne : 3").into_bytes(), "7015"),
        ("utf16", b"\xFF\xFEr\x00e\x00".to_vec(), "7015"),
        ("pas-utf8", b"remarques 1\n\xC3(\n".to_vec(), "7015"),
        ("lourd", trop, "7015"),
        ("binaire", (0..=255u8).collect(), "7015"),
    ];
    for (nom, octets, code) in cas {
        let (dir, fichier) = remarques_sur_disque(&format!("refus-{nom}"), &octets);
        let sortie = Command::new(env!("CARGO_BIN_EXE_lydite")).arg("remarques").arg(&fichier).output().unwrap();
        let erreur = String::from_utf8_lossy(&sortie.stderr);
        assert_eq!(sortie.status.code(), Some(2), "{nom} : {}", dit(&sortie));
        assert!(sortie.stdout.is_empty() && !erreur.contains("panicked"), "{nom} : {}", dit(&sortie));
        let lignes: Vec<&str> = erreur.lines().collect();
        assert_eq!(lignes.len(), 4, "{nom} : {erreur}");
        assert!(lignes[0].starts_with(&format!("lydite : {code}")), "{nom} : {erreur}");
        for (ligne, debut) in lignes[1..].iter().zip(["  rule: ", "  seen: ", "  fix: "]) {
            assert!(ligne.starts_with(debut) && ligne.len() > debut.len(), "{nom} : {erreur}");
        }
        let _ = fs::remove_dir_all(&dir);
    }
    // Un fichier qu'on ne lit pas, absent ou dossier : le refus 6006, qui nomme son chemin, et sort en 2 aussi.
    let dir = neuf("refus-absent");
    for chemin in [dir.join("absent.lydite"), dir.clone()] {
        let sortie = Command::new(env!("CARGO_BIN_EXE_lydite")).arg("remarques").arg(&chemin).output().unwrap();
        let erreur = String::from_utf8_lossy(&sortie.stderr);
        assert_eq!(sortie.status.code(), Some(2), "{}", dit(&sortie));
        assert!(erreur.starts_with("lydite : 6006 lancer.entree_sortie\n"), "{erreur}");
        assert!(erreur.contains(&format!("reading the remarks {}", chemin.display())), "{erreur}");
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn kraken_remarques_veut_un_fichier_et_un_seul() {
    let (dir, fichier) = remarques_sur_disque("remarques-ligne", b"remarques 1\n");
    let cas: Vec<(Vec<&std::ffi::OsStr>, &str)> = vec![
        (vec![], "`remarks`: the remarks file is missing"),
        (vec!["--decoupe".as_ref(), fichier.as_os_str()], "« --decoupe » is a flag"),
        (vec![fichier.as_os_str(), "autre".as_ref()], "« autre » follows it"),
    ];
    for (args, vu) in cas {
        let sortie = Command::new(env!("CARGO_BIN_EXE_lydite")).arg("remarques").args(&args).output().unwrap();
        let erreur = String::from_utf8_lossy(&sortie.stderr);
        assert_eq!(sortie.status.code(), Some(2), "{args:?} : {}", dit(&sortie));
        assert!(erreur.starts_with("lydite : 1006 contrat.commande_mal_formee\n"), "{erreur}");
        assert!(erreur.contains(vu) && erreur.contains("lydite remarks <file>"), "{erreur}");
    }
    // Le mot est dans la liste fermée que le refus 1005 donne.
    let sortie = Command::new(env!("CARGO_BIN_EXE_lydite")).arg("Remarques").output().unwrap();
    let erreur = String::from_utf8_lossy(&sortie.stderr);
    assert!(erreur.starts_with("lydite : 1005 contrat.commande_inconnue\n"), "{erreur}");
    assert!(erreur.contains(", remarks, ") && !erreur.contains("<file>"), "{erreur}");
    let _ = fs::remove_dir_all(&dir);
}

/// Les modèles des tentatives de la vague `vague`, d'après ses `main.lancement`, dans l'ordre du fil et joints par des
/// virgules.
fn modeles_de(fil: &str, vague: &str) -> String {
    let siens =
        lignes_de(fil, "main.lancement").into_iter().filter(|ligne| ligne.contains(&format!(r#""vague":"{vague}""#)));
    let modele = |ligne: &str| {
        let debut = ligne.find(r#""modele":""#).unwrap() + 10;
        ligne[debut..].split('"').next().unwrap().to_string()
    };
    siens.map(modele).collect::<Vec<_>>().join(",")
}

#[test]
fn le_relecteur_et_la_correction_partent_chacun_sur_leur_effort() {
    // Claude Code applique `max` au relecteur (opus) et `low` à la correction (sonnet), comme ces mains le déclarent :
    // `effort_relecteur` pour l'un, `effort_relance` pour l'autre. Les tâches (haiku) ne déclarent rien : `effort`
    // n'est pas posé, et leur `applied.effort` ne se compare à rien.
    let essai = Essai::nouveau("efforts-relecture", Some("claude-opus-5-5"));
    essai.poser_les_efforts(
        "effort_relecteur = max\neffort_relance = low\n",
        &[("claude-opus-5-5", "max"), ("sonnet", "low"), ("haiku", "high")],
    );
    essai.remarques(1, &remarques_justes());
    let sortie = essai.lancer();
    assert_eq!(sortie.status.code(), Some(0), "{}", dit(&sortie));
    let fil = essai.fil();
    assert!(!fil.contains("applied.effort"), "{fil}");
    let erreur = String::from_utf8_lossy(&sortie.stderr);
    assert!(erreur.contains("review taken: "), "{erreur}");
    assert!(erreur.contains("correction assembled: "), "{erreur}");
    // Les fiches : deux pour le plan, une pour la correction, aux modèle et effort de la relance, bornée aux fichiers
    // des tâches critiques. Aucune pour les relecteurs, dont les vagues sont des copies.
    let fiches = lignes_de(&fil, "vague.fiche");
    let ouvertes = vagues(&fil);
    let siennes: Vec<usize> = ouvertes
        .iter()
        .map(|vague| fiches.iter().filter(|fiche| fiche.contains(&format!(r#""vague":"{vague}""#))).count())
        .collect();
    assert_eq!(siennes[..3], [2, 0, 1], "le plan, le relecteur, la correction : {fiches:#?}");
    let de_la_correction = concat!(
        r#""main":1,"modele":"sonnet","relance":"sonnet","effort":"low","effort_relance":"low","#,
        r#""fichiers":"sortie/","critique":false,"rouge":null,"#
    );
    assert!(fiches[2].contains(de_la_correction), "{}", fiches[2]);
    let _ = fs::remove_dir_all(&essai.racine);

    // Les deux rôles croisés : le relecteur déclare `max` et Claude Code lui applique `low` : l'écart le tue, et sa
    // relecture est classée.
    let essai = Essai::nouveau("efforts-relecteur-ecart", Some("claude-opus-5-5"));
    essai.poser_les_efforts(
        "effort_relecteur = max\neffort_relance = low\n",
        &[("claude-opus-5-5", "low"), ("sonnet", "low"), ("haiku", "high")],
    );
    essai.remarques(1, &remarques_justes());
    let sortie = essai.lancer();
    assert_ne!(sortie.status.code(), Some(0), "{}", dit(&sortie));
    let ecart = r#"applied.effort \"low\", declared \"max\""#;
    assert!(essai.fil().contains(ecart), "{}", essai.fil());
    let _ = fs::remove_dir_all(&essai.racine);

    // La correction déclare `low` (`effort_relance`) et Claude Code lui applique `max` : l'écart la tue.
    let essai = Essai::nouveau("efforts-correction-ecart", Some("claude-opus-5-5"));
    essai.poser_les_efforts(
        "effort_relecteur = max\neffort_relance = low\n",
        &[("claude-opus-5-5", "max"), ("sonnet", "max"), ("haiku", "high")],
    );
    essai.remarques(1, &remarques_justes());
    let sortie = essai.lancer();
    assert_ne!(sortie.status.code(), Some(0), "{}", dit(&sortie));
    let ecart = r#"applied.effort \"max\", declared \"low\""#;
    assert!(essai.fil().contains(ecart), "{}", essai.fil());
    let _ = fs::remove_dir_all(&essai.racine);
}

/// Le plan des essais, dont la tâche `a` demande l'effort `a_effort` et la tâche `b` l'effort `b_effort`.
fn plan_a_efforts(a_effort: &str, b_effort: &str) -> String {
    PLAN.replace("tache a\n", &format!("tache a\neffort : {a_effort}\n"))
        .replace("tache b\n", &format!("tache b\neffort : {b_effort}\n"))
}

#[test]
fn l_effort_d_une_tache_remplace_celui_du_profil_pour_ses_deux_tentatives_et_se_dit_au_recu() {
    let essai = Essai::nouveau("effort-de-tache", Some("claude-opus-5-5"));
    // Le profil pose `high` à la main et à sa relance (donc à la correction), et permet `low` et `high`. Les deux
    // tâches (haiku) demandent `low` : Claude Code leur applique `low`, que Lydite ne tolère que si c'est ce que la
    // tâche a déclaré. La correction (sonnet) déclare `effort_relance`, `high`. Le relecteur n'a pas de clé.
    essai.poser_les_efforts(
        "effort = high\neffort_relance = high\nefforts_permis = low, high\n",
        &[("haiku", "low"), ("sonnet", "high")],
    );
    fs::write(essai.racine.join("plan.lydite"), plan_a_efforts("low", "low")).unwrap();
    essai.remarques(1, &remarques_justes());
    essai.remarques(2, &sans_remarque());
    let sortie = essai.lancer();
    assert_eq!(sortie.status.code(), Some(0), "{}", dit(&sortie));
    let fil = essai.fil();
    // Au fil, chaque lancement dit l'effort de sa tentative : `low` aux tâches, `high` à la correction, rien aux deux
    // relecteurs (le second relit la tête de la correction), dont le profil ne pose pas l'effort.
    let lancements = lignes_de(&fil, "main.lancement");
    let de = |modele: &str| -> Vec<&str> {
        let cle = format!(r#""modele":"{modele}""#);
        lancements.iter().copied().filter(|ligne| ligne.contains(&cle)).collect()
    };
    let (taches, correction, relecteur) = (de("haiku"), de("sonnet"), de("claude-opus-5-5"));
    assert_eq!((taches.len(), correction.len(), relecteur.len()), (2, 1, 2), "{lancements:?}");
    assert!(taches.iter().all(|ligne| ligne.contains(r#""modele":"haiku","effort":"low","mur""#)), "{taches:?}");
    assert!(correction[0].contains(r#""modele":"sonnet","effort":"high","mur""#), "{correction:?}");
    assert!(relecteur.iter().all(|ligne| !ligne.contains(r#""effort":"#)), "{relecteur:?}");
    // `lydite etat` dit l'effort de chaque rôle de la vague, et du défaut de Claude Code pour le relecteur.
    let etat = essai.etat();
    let dit_etat = String::from_utf8_lossy(&etat.stdout).into_owned();
    let ligne = "Effort: hand: low; reviewer: Claude Code's default; correction: high";
    assert!(dit_etat.lines().any(|vue| vue == ligne), "{dit_etat}");
    let _ = fs::remove_dir_all(&essai.racine);

    // La preuve que le plan, et non le profil, a donné `low` : sans la ligne `effort` du plan, les mêmes mains
    // déclarent `high` à leur première tentative, et Claude Code, qui leur applique `low`, y fait un écart qui les
    // tue (la relance, à `high`, passe).
    let essai = Essai::nouveau("effort-du-profil-seul", Some("claude-opus-5-5"));
    essai.poser_les_efforts("effort = high\neffort_relance = high\n", &[("haiku", "low"), ("sonnet", "high")]);
    essai.remarques(1, &remarques_justes());
    let sortie = essai.lancer();
    let ecart = r#"applied.effort \"low\", declared \"high\""#;
    assert!(essai.fil().contains(ecart), "{}\n{}", dit(&sortie), essai.fil());
    let _ = fs::remove_dir_all(&essai.racine);
}

#[test]
fn un_effort_de_tache_hors_des_efforts_permis_du_profil_est_refuse_en_6033_avant_toute_main() {
    let essai = Essai::nouveau("effort-non-permis", Some("claude-opus-5-5"));
    essai.poser_les_efforts("efforts_permis = low, high\n", &[]);
    // La tâche `a` demande `max`, que le profil ne permet pas ; la tâche `b` demande `low`, qu'il permet.
    fs::write(essai.racine.join("plan.lydite"), plan_a_efforts("max", "low")).unwrap();
    let sortie = essai.lancer();
    assert_eq!(sortie.status.code(), Some(2), "{}", dit(&sortie));
    let erreur = String::from_utf8_lossy(&sortie.stderr).into_owned();
    assert!(erreur.contains("lydite : 6033 lancer.effort_non_permis"), "{erreur}");
    assert!(erreur.contains("A plan asks only for an effort that the profile allows (`efforts_permis`)."), "{erreur}");
    assert!(erreur.contains("task a asks for effort max"), "la preuve nomme la tâche et l'effort : {erreur}");
    assert!(!erreur.contains("task b asks"), "{erreur}");
    assert!(erreur.contains("widen `efforts_permis`") && erreur.contains("lydite accept <profile>"), "{erreur}");
    // Rien n'est parti : ni vague ni main au fil, qui n'existe même pas.
    assert!(!essai.dossier.join("fil.jsonl").exists(), "le fil ne doit pas exister");
    // Le même plan avec un effort permis part, et écrit son fil au même endroit : la vérification ci-dessus peut voir
    // un fil quand il y en a un.
    fs::write(essai.racine.join("plan.lydite"), plan_a_efforts("low", "low")).unwrap();
    essai.poser_les_efforts("", &[("haiku", "low")]);
    essai.remarques(1, &remarques_justes());
    let sortie = essai.lancer();
    let erreur = String::from_utf8_lossy(&sortie.stderr).into_owned();
    assert!(!erreur.contains("6033 lancer.effort_non_permis"), "{erreur}");
    assert!(essai.dossier.join("fil.jsonl").exists(), "{}", dit(&sortie));
    assert!(lignes_de(&essai.fil(), "main.lancement").len() >= 2, "{}", essai.fil());
    let _ = fs::remove_dir_all(&essai.racine);
}

#[test]
fn le_travail_critique_se_relit_et_sa_correction_s_assemble() {
    let essai = Essai::nouveau("relue", Some("claude-opus-5-5"));
    essai.remarques(1, &remarques_justes());
    // Le second relecteur, qui relit la tête de la correction, est le second lancement de relecteur : rien de bloquant.
    essai.remarques(2, &une_remarque_simple());
    let sortie = essai.lancer();
    assert_eq!(sortie.status.code(), Some(0), "{}", dit(&sortie));
    let fil = essai.fil();
    let ouvertes = vagues(&fil);
    let [v, r, c, s] = &ouvertes[..] else {
        panic!("la vague, le relecteur, la correction, le second relecteur : {fil}")
    };
    // Sur stderr : les tâches, puis la relecture, la correction assemblée, d'où la vague finit, et la seconde
    // relecture.
    let erreur = String::from_utf8_lossy(&sortie.stderr);
    let t2 = {
        let fusions = lignes_de(&fil, "vague.fusion");
        let derniere = fusions.last().unwrap();
        let debut = derniere.find(r#""sha":""#).unwrap() + 7;
        derniere[debut..].split('"').next().unwrap().to_string()
    };
    assert!(erreur.contains(&format!("review taken: main-{r}-1 · 2 remarks, 1 blocking\n")), "{erreur}");
    assert!(erreur.contains(&format!("correction assembled: main-{c}-1 · the wave ends at {t2}\n")), "{erreur}");
    assert!(erreur.contains(&format!("second review taken: main-{s}-1 · 1 remarks, none blocking\n")), "{erreur}");
    // Le texte de chaque remarque, que l'humain lit là sans ouvrir le fil : déclarée, et bloquante si elle l'est ; les
    // deux relectures le disent.
    let dites = format!(
        "remark 1 of main-{r}-1 (declared, blocking) · sortie/a.txt:3\n  | Le test ne peut pas echouer.\n  | Ajouter \
         une assertion.\nremark 2 of main-{r}-1 (declared) · sortie/a.txt\n  | Un nom peu clair.\n"
    );
    assert!(erreur.contains(&dites), "{erreur}");
    let seconde = format!("remark 1 of main-{s}-1 (declared) · sortie/correction.txt\n  | Un mot de trop.\n");
    assert!(erreur.contains(&seconde), "{erreur}");
    // Les deux relectures sont au fil, avec le texte de chaque relecteur ; la correction est liée à la vague relue.
    let notees = lignes_de(&fil, "vague.relecture");
    let [notee, seconde] = &notees[..] else { panic!("{fil}") };
    assert!(
        notee.contains(&format!(r#""vague":"{r}","relue":"{v}","n":2,"bloquantes":1,"remarques":"remarques 2"#)),
        "{notee}"
    );
    assert!(
        seconde.contains(&format!(r#""vague":"{s}","relue":"{v}","n":1,"bloquantes":0,"remarques":"remarques 2"#)),
        "{seconde}"
    );
    let verdicts = lignes_de(&fil, "vague.verdict");
    assert!(verdicts.last().is_some_and(|verdict| verdict.contains(&format!(r#""sha":"{t2}""#))), "{fil}");
    assert!(fil.contains(&format!(r#""type":"vague.correction","vague":"{c}","corrige":"{v}""#)), "{fil}");
    // Les modèles : `modele` aux tâches, la clé `relecteur` du profil au relecteur (ici une valeur qui n'est pas son
    // défaut), `relance` à la correction.
    let modeles = (modeles_de(&fil, v), modeles_de(&fil, r), modeles_de(&fil, c));
    assert_eq!(modeles, ("haiku,haiku".to_string(), "claude-opus-5-5".to_string(), "sonnet".to_string()));
    // Le relecteur a joué lui-même `lydite remarques REMARQUES.lydite`, que son PATH trouve : sans rien dire, code 0.
    assert_eq!((essai.garde("code-1.txt").trim(), essai.garde("preuve-1.txt")), ("0", String::new()));
    let separateur = if cfg!(windows) { ';' } else { ':' };
    let (tete, _) = path_garde(&essai.main.join("path-relecteur-1.txt"))
        .split_once(separateur)
        .map(|(t, r)| (t.to_string(), r.to_string()))
        .expect("un PATH de plusieurs dossiers");
    let exe = Path::new(env!("CARGO_BIN_EXE_lydite")).parent().unwrap();
    assert_eq!(fs::canonicalize(tete).unwrap(), fs::canonicalize(exe).unwrap());
    // Son bac portait le diff du seul travail critique, et la correction a reçu la seule remarque bloquante.
    let diff = essai.garde("diff-1.txt");
    assert!(diff.contains(&format!("diff --git a/sortie/main-{v}-1.txt b/sortie/main-{v}-1.txt")), "{diff}");
    assert!(!diff.contains("autre/"), "{diff}");
    // Et la preuve que Lydite a rejouée sur la tête relue : la commande de la vague, le commit, la sortie.
    let tete_relue = {
        let siennes: Vec<&str> =
            lignes_de(&fil, "vague.fusion").into_iter().filter(|l| l.contains(&format!(r#""vague":"{v}""#))).collect();
        let derniere = siennes.last().unwrap();
        let debut = derniere.find(r#""sha":""#).unwrap() + 7;
        derniere[debut..].split('"').next().unwrap().to_string()
    };
    let preuve = essai.garde("preuve-lydite-1.txt");
    let entete =
        format!("Proof command: {VERIFIER}\nReplayed green by Lydite on commit: {tete_relue}\nOutput (last 4000");
    assert!(preuve.starts_with(&entete), "{preuve}");
    let correction = essai.garde("correction.txt");
    assert!(correction.contains("sortie/a.txt, ligne 3 : Le test ne peut pas echouer."), "{correction}");
    assert!(!correction.contains("Un nom peu clair"), "{correction}");
    // La branche de la vague a avancé à la tête de la correction, qui porte son fichier ; le bac du relecteur est
    // retiré.
    let branche = format!("lydite/vague-{v}");
    assert_eq!(git(&essai.depot, &["rev-parse", &branche]), t2);
    let arbre = git(&essai.depot, &["ls-tree", "-r", "--name-only", &branche]);
    assert_eq!(arbre, format!("autre/main-{v}-2.txt\nsortie/correction.txt\nsortie/main-{v}-1.txt"));
    assert!(!essai.dossier.join("bacs").join(format!("main-{r}-1")).exists(), "le bac du relecteur est retiré");
    assert_eq!(git(&essai.depot, &["branch", "--list", &format!("lydite/main-{r}-1")]), "");
    // `lydite etat` montre la chaîne entière et sort en 0.
    let etat = essai.etat();
    let montre = String::from_utf8_lossy(&etat.stdout);
    assert_eq!(etat.status.code(), Some(0), "{montre}");
    assert!(montre.contains("Review: 2 remarks, 1 blocking. Second review: 1 remarks, 0 blocking\n"), "{montre}");
    assert!(montre.contains(&format!("Correction: main-{c}-1 correction : assembled")), "{montre}");
    let _ = fs::remove_dir_all(&essai.racine);
}

#[test]
fn une_vague_que_plus_personne_ne_lit_se_relit_se_corrige_et_rend_son_code() {
    // `lydite launch … 2>&1 | head` : la sortie et l'erreur vont à un tube dont le lecteur est déjà parti.
    let essai = Essai::nouveau("non-lue", Some("claude-opus-5-5"));
    essai.remarques(1, &remarques_justes());
    essai.remarques(2, &sans_remarque());
    let (lecteur, ecrivain) = std::io::pipe().unwrap();
    drop(lecteur);
    let mut commande = essai.kraken();
    commande.args(["lancer", "essai", "--plan"]).arg(essai.racine.join("plan.lydite")).arg("--depot").arg(&essai.depot);
    let statut = commande.stdout(ecrivain.try_clone().unwrap()).stderr(ecrivain).status().unwrap();
    assert_eq!(statut.code(), Some(0));
    // Après les mains, tout s'est fait : la relecture, sa correction, la seconde relecture, le sceau et la fin.
    let fil = essai.fil();
    assert_eq!(lignes_de(&fil, "vague.relecture").len(), 2, "{fil}");
    assert_eq!(lignes_de(&fil, "vague.correction").len(), 1, "{fil}");
    let dernieres: Vec<&str> = fil.lines().rev().take(2).collect();
    assert!(dernieres[1].contains(r#""type":"vague.sceau""#), "{fil}");
    assert!(dernieres[0].contains(r#""type":"vague.fin""#) && dernieres[0].ends_with(r#""code":0}"#), "{fil}");
    let _ = fs::remove_dir_all(&essai.racine);
}

#[test]
fn un_relecteur_sans_fichier_classe_la_relecture_et_rien_ne_se_pousse() {
    // Le relecteur n'écrit rien : sa propre preuve échoue (6006, code 2), et celle de Kraken aussi (7014), deux fois.
    // Le profil ne dit rien de `relecteur` : ses deux tentatives partent sur le défaut, opus.
    let essai = Essai::nouveau("classee", None);
    let sortie = essai.lancer();
    assert_eq!(sortie.status.code(), Some(1), "{}", dit(&sortie));
    let erreur = String::from_utf8_lossy(&sortie.stderr);
    assert!(erreur.contains("lydite : 7016 vague.relecture_manquee\n"), "{erreur}");
    assert!(erreur.contains("is set aside: main-"), "{erreur}");
    assert!(erreur.contains("7014 vague.bac_touche"), "{erreur}");
    assert!(!erreur.contains("review taken"), "{erreur}");
    assert_eq!(essai.garde("code-1.txt").trim(), "2");
    assert!(essai.garde("preuve-1.txt").starts_with("lydite : 6006 lancer.entree_sortie\n"));
    // Ni relecture ni correction au fil, mais le refus 7016 de la forge, noté sur la vague relue.
    let fil = essai.fil();
    let ouvertes = vagues(&fil);
    let [v, r] = &ouvertes[..] else { panic!("la vague et le relecteur : {fil}") };
    assert_eq!(modeles_de(&fil, r), "opus,opus");
    assert!(!fil.contains(r#""type":"vague.relecture""#) && !fil.contains(r#""type":"vague.correction""#), "{fil}");
    let refus = lignes_de(&fil, "forge.refus");
    let [refus] = &refus[..] else { panic!("{fil}") };
    assert!(refus.contains(&format!(r#""vague":"{v}","code":7016"#)), "{refus}");
    // La branche de la vague est restée à sa tête, et `lydite etat` sort en 1.
    let tete = git(&essai.depot, &["rev-parse", &format!("lydite/vague-{v}")]);
    let fusions = lignes_de(&fil, "vague.fusion");
    assert!(fusions.last().unwrap().contains(&format!(r#""sha":"{tete}""#)), "{fil}");
    assert_eq!(essai.etat().status.code(), Some(1));
    let _ = fs::remove_dir_all(&essai.racine);
}

#[test]
fn sous_api_relecteur_le_relecteur_parle_chez_anthropic_et_les_autres_mains_chez_le_fournisseur() {
    // Le profil nomme un fournisseur, `relecteur = opus` et `api_relecteur = anthropic`. Le premier relecteur a une
    // remarque bloquante : la correction part, puis le second relecteur relit sa tête.
    let essai = Essai::nouveau("relecteur-anthropic", Some("opus"));
    essai.poser_les_efforts(&format!("api = {API}\ncle = {VARIABLE}\napi_relecteur = anthropic\n"), &[]);
    essai.remarques(1, &remarques_justes());
    essai.remarques(2, &sans_remarque());
    let mut commande = essai.kraken();
    commande.envs(HUMAIN).env(VARIABLE, LEURRE);
    commande.args(["lancer", "essai", "--plan"]).arg(essai.racine.join("plan.lydite")).arg("--depot");
    let sortie = commande.arg(&essai.depot).output().unwrap();
    assert_eq!(sortie.status.code(), Some(0), "{}", dit(&sortie));
    let fil = essai.fil();
    let ouvertes = vagues(&fil);
    let [v, r, c, s] = &ouvertes[..] else {
        panic!("la vague, le relecteur, la correction, le second relecteur : {fil}")
    };
    // Les `main.fournisseur` de chaque vague, qui portent tous l'hôte du fournisseur.
    let fournisseurs = lignes_de(&fil, "main.fournisseur");
    assert!(fournisseurs.iter().all(|ligne| ligne.contains(&format!(r#""fournisseur":"{HOTE}""#))), "{fil}");
    let notes = |vague: &str| fournisseurs.iter().filter(|l| l.contains(&format!(r#""vague":"{vague}""#))).count();
    // (a) Les mains des tâches et de la correction parlent au fournisseur : son URL, sa clé, ni le jeton de l'humain ni
    // la variable que `cle` nomme ; le fil note le fournisseur de chacune.
    let parlent = [format!("env-main-{v}-1.txt"), format!("env-main-{v}-2.txt"), "env-correction.txt".to_string()];
    for garde in &parlent {
        let variables = essai.variables(garde);
        assert_eq!(variables.get("ANTHROPIC_BASE_URL").map(String::as_str), Some(API), "{garde}");
        assert_eq!(variables.get("ANTHROPIC_API_KEY").map(String::as_str), Some(LEURRE), "{garde}");
        let jeton = variables.get("ANTHROPIC_AUTH_TOKEN");
        assert!(jeton.is_none(), "{garde} : {jeton:?}");
        assert!(!variables.contains_key(VARIABLE), "{garde} : {VARIABLE} passe");
    }
    assert_eq!((notes(v), notes(c)), (2, 1), "{fil}");
    // (b) Les deux relecteurs parlent chez Anthropic, sous la connexion de l'humain : ni l'URL ni la clé du
    // fournisseur, ni la variable que `cle` nomme, mais le jeton, la clé et l'URL de l'humain tels quels ; ils partent
    // sous `opus`, et le fil ne note aucun fournisseur pour eux.
    for n in [1, 2] {
        let garde = format!("env-relecteur-{n}.txt");
        let variables = essai.variables(&garde);
        for (nom, valeur) in HUMAIN {
            assert_eq!(variables.get(nom).map(String::as_str), Some(valeur), "{garde} : {nom}");
        }
        assert!(!variables.contains_key(VARIABLE), "{garde} : {VARIABLE} passe");
    }
    assert_eq!((modeles_de(&fil, r), modeles_de(&fil, s)), ("opus".to_string(), "opus".to_string()));
    assert_eq!((notes(r), notes(s)), (0, 0), "{fil}");
    // (c) La clé n'est écrite nulle part de ce que Lydite écrit : ni dans son dossier, fil compris, ni sur ses sorties.
    rien_n_ecrit(&essai.dossier, LEURRE);
    let (stdout, stderr) = (String::from_utf8_lossy(&sortie.stdout), String::from_utf8_lossy(&sortie.stderr));
    assert!(!stdout.contains(LEURRE) && !stderr.contains(LEURRE), "{}", dit(&sortie));
    let _ = fs::remove_dir_all(&essai.racine);
}
