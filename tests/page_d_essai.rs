//! `docs/try-it-yourself.md`, rejouée sur le binaire lui-même : les parties 2 à 4 de la page ne montrent que des lignes
//! que Lydite écrit. Les blocs `bash` des parties 2 et 3 se jouent dans l'ordre, dans un seul `sh`, et le bloc `text`
//! qui suit un bloc `bash` est sa sortie. La vague rouge de la partie 4, dont le bloc porte ses propres commandes
//! (`$ `), se joue à part, avec une fausse main. Ni l'installation (partie 1) ni le second exemple (partie 5) ne se
//! jouent. Sous Linux seulement, comme la page. Sans cargo, sans vrai `claude` ni vrai `gh`, sans réseau et sans mur :
//! un faux srt joue la preuve telle quelle.

#![cfg(target_os = "linux")]

use std::fs;
use std::path::PathBuf;
use std::process::Command;

/// Le faux srt : il saute `--settings <fichier>`, puis joue la preuve.
const FAUX_SRT: &str = r#"#!/bin/sh
[ "$1" = --version ] && echo 0.0.78 && exit 0
shift 2
exec "$@"
"#;

/// Le faux `gh` : il se dit connecté, et note ses appels.
const FAUX_GH: &str = r#"#!/bin/sh
echo "$*" >> "$0.appels"
"#;

/// La fausse main : elle rend à Lydite les réglages qu'il lui passe, dit le mur inactif, garde sa consigne, écrit le
/// `total.sh` de la branche `broken`, et finit en disant sa preuve verte.
const FAUSSE_MAIN: &str = r#"#!/bin/sh
ici=$0
while [ $# -gt 0 ]; do
  case $1 in --settings) reglages=$2 ;; --model) modele=$2 ;; esac
  shift
done
repondre() {
  printf '{"type":"control_response","response":{"subtype":"success","request_id":"%s","response":%s}}\n' "$1" "$2"
}
regles() {
  regle='{"behavior":"'$1'","source":"flagSettings","rule":&}'
  printf '%s' "$reglages" | sed 's/.*"'$1'":\[\([^]]*\)\].*/\1/; s/"[^"]*"/'"$regle"'/g'
}
sources='[{"source":"flagSettings"}]'
repondre get_settings '{"applied":{"model":"'$modele'"},"effective":'"$reglages"',"sources":'$sources'}'
repondre list_permission_rules '{"state":{"rules":['"$(regles allow),$(regles deny)"']}}'
repondre get_hooks_listing '{"policy":{"allDisabled":true}}'
repondre get_sandbox_dialog '{"enabled":false}'
cat >> "$ici.consignes"
git show broken:total.sh > total.sh
cat <<'FIN'
{"type":"system","subtype":"init","tools":["Bash","Edit"],"mcp_servers":[],"permissionMode":"acceptEdits"}
{"type":"result","subtype":"success","is_error":false,"result":"total.sh is written.\nPREUVE: vert"}
FIN
"#;

/// Qui lit la page : un dossier personnel neuf, un dossier où taper, et `bin`, en tête de son `PATH`, où sont `lydite`
/// et les faux programmes. Lydite n'y cherche `gh` et `claude` que là : l'essai qui ne les pose pas joue sans eux.
struct Lecteur {
    racine: PathBuf,
}

impl Lecteur {
    fn neuf(nom: &str) -> Lecteur {
        // Un nom court : sous `/tmp`, le dossier de Lydite tient dans les 51 octets que `doctor` lui permet.
        let racine = std::env::temp_dir().join(format!("page-{nom}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&racine);
        for dossier in ["you", "ici", "bin"] {
            fs::create_dir_all(racine.join(dossier)).unwrap();
        }
        std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_lydite"), racine.join("bin").join("lydite")).unwrap();
        let lecteur = Lecteur { racine };
        lecteur.programme("srt", FAUX_SRT);
        lecteur
    }

    /// Pose un faux programme dans `bin`. `install` en écrit une copie : un autre essai qui lance un processus au même
    /// instant n'en tient pas le descripteur d'écriture, et son `exec` ne rend pas « Text file busy ».
    fn programme(&self, nom: &str, texte: &str) {
        let source = self.racine.join(nom);
        fs::write(&source, texte).unwrap();
        let pose = Command::new("install").args(["-m", "755"]).arg(source).arg(self.racine.join("bin")).status();
        assert!(pose.unwrap().success(), "{nom}");
    }

    /// Joue ces blocs dans l'ordre, dans un seul `sh`, depuis `ici`. Rend le code et la sortie de chacun, stderr
    /// compris. Ce qui change d'un passage ou d'une machine à l'autre y est écrit comme dans la page : `<commit>`,
    /// `<id>` pour celui d'une vague ou d'une répétition, `<version>` pour celle de git, `<n>` pour des secondes.
    fn jouer(&self, blocs: &[&str]) -> Vec<(String, String)> {
        const MASQUER: &str = "s/\\b[0-9a-f]{40}\\b/<commit>/g; s/[0-9]+_[0-9]+_[0-9]+/<id>/g; \
            s/[0-9]+ s(\\)|$)/<n> s\\1/; s/(git version) .*/\\1 <version>/";
        let script: String = blocs.iter().map(|bloc| format!("{bloc}\necho \"@fin $?\"\n")).collect();
        let bin = self.racine.join("bin");
        // Rien de l'environnement de qui lance l'essai, que son `PATH`.
        let sortie = Command::new("sh")
            .args(["-c", &format!("{{\n{script}}} 2>&1 | sed -E '{MASQUER}'")])
            .current_dir(self.racine.join("ici"))
            .env_clear()
            .env("PATH", format!("{}:{}", bin.display(), std::env::var("PATH").unwrap()))
            .env("HOME", self.racine.join("you"))
            .env("LYDITE_GH", bin.join("gh"))
            .env("LYDITE_CLAUDE", bin.join("claude"))
            .output()
            .unwrap();
        let sortie = String::from_utf8(sortie.stdout).unwrap();
        let (mut jouees, mut lignes) = (Vec::new(), String::new());
        for ligne in sortie.lines() {
            match ligne.strip_prefix("@fin ") {
                Some(code) => jouees.push((code.to_string(), std::mem::take(&mut lignes))),
                None => lignes.push_str(&format!("{ligne}\n")),
            }
        }
        assert_eq!(jouees.len(), blocs.len(), "{sortie}");
        jouees
    }
}

impl Drop for Lecteur {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.racine);
    }
}

/// Les blocs de la page, dans l'ordre : la langue de chacun, et son texte.
fn blocs() -> Vec<(String, String)> {
    let page = include_str!("../docs/try-it-yourself.md").replace("\r\n", "\n");
    let blocs = page.split("\n```").skip(1).step_by(2).map(|bloc| bloc.split_once('\n').unwrap());
    blocs.map(|(langue, texte)| (langue.to_string(), texte.to_string())).collect()
}

/// La sortie a les lignes de la page, et elles seules ; `[…]`, dans la page, en saute.
fn compare(page: &str, sortie: &str) {
    let (mut vues, mut saute) = (sortie.lines(), false);
    for ligne in page.lines() {
        if ligne == "[…]" {
            saute = true;
            continue;
        }
        let vue = if saute { vues.any(|vue| vue == ligne) } else { vues.next() == Some(ligne) };
        assert!(vue, "la page dit « {ligne} », et Lydite :\n{sortie}");
        saute = false;
    }
    assert!(saute || vues.next().is_none(), "la page s'arrête avant la fin de :\n{sortie}");
}

#[test]
fn les_commandes_de_la_page_rendent_les_lignes_qu_elle_montre() {
    let blocs = blocs();
    // Tous les blocs de la page. Le premier installe des paquets et ne se joue pas ; puis le jouet, `doctor`, la bonne
    // branche, la cassée, le ménage ; puis la vague, que joue l'autre essai ; le dernier vient d'un exemple que la page
    // donne à lire, et qu'aucun essai ne joue.
    let langues: Vec<&str> = blocs.iter().map(|(langue, _)| langue.as_str()).collect();
    let attendues = ["bash", "bash", "bash", "text", "bash", "text", "bash", "text", "bash", "text", "text"];
    assert_eq!(langues, attendues);
    assert!(blocs[0].1.contains("sandbox-runtime@0.0.78"), "le srt que la page installe est celui que `doctor` dit");
    let rangs: Vec<usize> = (1..blocs.len()).filter(|&rang| langues[rang] == "bash").collect();
    let commandes: Vec<&str> = rangs.iter().map(|&rang| blocs[rang].1.as_str()).collect();
    let lecteur = Lecteur::neuf("commandes");
    let mut jouees = lecteur.jouer(&commandes);
    // Ce qui manque à `doctor` est ce que la page dit. Sous un `TMPDIR` long (celui d'un bac), et là seulement, le
    // dossier de Lydite manque aussi : `doctor` le refuse au-delà de 51 octets. C'est l'essai qui le pose là.
    let doctor = jouees[1].1.clone();
    let mut attendus = vec!["gh", "claude", "claude login"];
    if lecteur.racine.join("you/.local/state/lydite").as_os_str().len() > 51 {
        attendus.push("state folder");
        jouees[1].1 = doctor.replace("not ready: 4 missing", "not ready: 3 missing");
    }
    let manques = doctor.lines().filter_map(|ligne| ligne.strip_prefix("missing ")?.split(": ").next());
    assert_eq!(manques.collect::<Vec<&str>>(), attendus, "{doctor}");
    for (&rang, (_, sortie)) in rangs.iter().zip(&jouees) {
        // Un bloc que ne suit pas sa sortie n'écrit rien.
        let montre = blocs.get(rang + 1).filter(|(langue, texte)| langue == "text" && !texte.starts_with("$ "));
        compare(montre.map_or("", |(_, texte)| texte), sortie);
    }
    // `doctor` finit en échec, et la preuve de la branche cassée est rouge.
    let codes: Vec<&str> = jouees.iter().map(|(code, _)| code.as_str()).collect();
    assert_eq!(codes, ["0", "1", "0", "1", "0"], "{jouees:?}");
    assert_eq!(fs::read_dir(lecteur.racine.join("ici")).unwrap().count(), 0, "le ménage de la page retire tout");
}

#[test]
fn la_vague_rouge_de_la_page_est_celle_que_lydite_mene_et_rien_n_est_pousse() {
    let blocs = blocs();
    let montree = blocs.iter().find(|(_, texte)| texte.starts_with("$ ")).expect("la vague de la page");
    let montree = format!("\n{}", montree.1);
    let montree: Vec<(&str, &str)> =
        montree.split("\n$ ").skip(1).map(|commande| commande.split_once('\n').unwrap()).collect();
    let jouet = blocs.iter().find(|(_, texte)| texte.contains("git init")).expect("le jouet de la page");
    let lecteur = Lecteur::neuf("vague");
    lecteur.programme("gh", FAUX_GH);
    lecteur.programme("claude", FAUSSE_MAIN);
    let profils = lecteur.racine.join("you/.local/state/lydite/profils");
    fs::create_dir_all(&profils).unwrap();
    fs::write(profils.join("stand-in.profil"), "sorte = claude\nmur = demande\n").unwrap();
    // Le distant est un dépôt nu à côté : `forge.test` ne se résout jamais, et `insteadOf` l'y renvoie.
    let distant = "git init -q --bare ../nu && git remote add origin https://forge.test/p/d &&
        git config \"url.$PWD/../nu.insteadOf\" https://forge.test/p/d && git push -q origin main &&
        lydite accept stand-in > ../accord";
    let commandes = [
        &jouet.1,
        distant,
        montree[0].0,
        montree[1].0,
        "git -C ../nu for-each-ref --format='%(refname)'",
        "cat ../../bin/gh.appels",
        "cd ~/.local/state/lydite/bacs/main-*-1 && sh check.sh",
    ];
    let jouees = lecteur.jouer(&commandes);
    let codes: Vec<&str> = jouees.iter().map(|(code, _)| code.as_str()).collect();
    assert_eq!(codes, ["0", "0", "1", "1", "0", "0", "1"], "{jouees:?}");
    assert_eq!(montree.len(), 2, "la page montre `launch`, puis `status`");
    compare(montree[0].1, &jouees[2].1);
    compare(montree[1].1, &jouees[3].1);
    // Rien n'est poussé, `gh` ne dit que sa connexion, et le travail de la tâche mise de côté reste dans son bac.
    assert_eq!(jouees[4].1, "refs/heads/main\n");
    assert_eq!(jouees[5].1, "auth status --hostname forge.test\n");
    assert_eq!(jouees[6].1, "the basket costs 12, total.sh says 6\n");
    // La seconde main, et elle seule, a reçu l'erreur de la première.
    let consignes = fs::read_to_string(lecteur.racine.join("bin/claude.consignes")).unwrap();
    assert_eq!(consignes.matches("the basket costs 12, total.sh says 6").count(), 1, "{consignes}");
}
