//! Un fichier marqué dans l'index d'un bac (`assume-unchanged`, `skip-worktree`) : git tait ce qui y change, `git add
//! -A` l'oublie en rendant 0, et la preuve, elle, lit le bac. Joué sur le binaire, par des vagues : un changement caché
//! ainsi rougit la tentative, qui le nomme (7026), et n'est jamais figé, car il peut être un mot de passe local. Et,
//! dans un dépôt en `sparse-checkout`, chaque copie est entière. Sous Unix seulement : la fausse main est un script
//! `sh`, qui rend à Lydite les réglages qu'il lui passe. Sans cargo, sans vrai `claude`, sans mur et sans réseau.

#![cfg(unix)]

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

/// La fausse main : elle rend à Lydite les réglages qu'il lui passe, joue `gestes` (du `sh`) dans son bac, où `$entree`
/// est sa consigne et `$ici` le dossier de l'essai, puis finit verte.
const FAUSSE_MAIN: &str = r#"#!/bin/sh
ici=$(cd "$(dirname "$0")" && pwd)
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
source='[{"source":"flagSettings"}]'
repondre get_settings '{"applied":{"model":"'$modele'"},"effective":'"$reglages"',"sources":'"$source"'}'
repondre list_permission_rules '{"state":{"rules":['"$(regles allow),$(regles deny)"']}}'
repondre get_hooks_listing '{"policy":{"allDisabled":true}}'
repondre get_sandbox_dialog '{"enabled":false}'
entree=$(cat)
. "$ici/gestes"
echo '{"type":"system","subtype":"init","tools":["Bash"],"mcp_servers":[],"permissionMode":"acceptEdits"}'
echo '{"type":"result","subtype":"success","is_error":false,"result":"PREUVE: vert"}'
"#;

const MARQUES: [&str; 2] = ["assume-unchanged", "skip-worktree"];

/// Ce que Lydite ne doit ni figer, ni dire.
const SECRET: &str = "mot-de-passe-42";

/// Les deux gestes qui ôtent les marques, que le refus dit à une main dont le changement fait partie du travail.
const OTER: &str = "git update-index --no-assume-unchanged a.txt\ngit update-index --no-skip-worktree a.txt\n";

/// Le geste que le refus demande d'abord : remettre le fichier, sans toucher à sa marque.
const REMETTRE: &str = "git show :a.txt > a.txt\n";

/// Un dépôt (`a.txt`, `b.txt`, `é.txt` et `loin/c.txt`, qui disent `vieux`), la fausse main, et un dossier de Lydite au
/// profil `libre` accepté.
struct Essai {
    dir: PathBuf,
}

impl Essai {
    fn neuf(nom: &str) -> Essai {
        let dir = std::env::temp_dir().join(format!("lydite-marque-{nom}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("depot").join("loin")).unwrap();
        fs::create_dir_all(dir.join("lydite").join("profils")).unwrap();
        let essai = Essai { dir };
        for fichier in ["a.txt", "b.txt", "é.txt", "loin/c.txt"] {
            fs::write(essai.dir.join("depot").join(fichier), "vieux\n").unwrap();
        }
        essai.git(&["init", "-q", "-b", "main"]);
        essai.git(&["add", "-A"]);
        essai.git(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "base"]);
        let (source, main) = (essai.dir.join("claude.source"), essai.dir.join("claude"));
        fs::write(&source, FAUSSE_MAIN).unwrap();
        // `install` écrit une copie : aucun autre essai n'en tient le descripteur d'écriture à son `exec`.
        assert!(Command::new("install").args(["-m", "755"]).args([source, main]).status().unwrap().success());
        fs::write(essai.dir.join("lydite").join("profils").join("libre.profil"), "sorte = claude\nmur = demande\n")
            .unwrap();
        let sortie = essai.lydite().args(["accept", "libre"]).output().unwrap();
        assert_eq!(sortie.status.code(), Some(0), "{}", dit(&sortie));
        essai
    }

    fn git(&self, args: &[&str]) -> String {
        let mut commande = Command::new("git");
        let sortie = self.a_part(&mut commande).args(args).output().unwrap();
        assert!(sortie.status.success(), "git {args:?} : {}", dit(&sortie));
        String::from_utf8_lossy(&sortie.stdout).trim().to_string()
    }

    /// La commande, dans le dépôt, sans ce que l'environnement de qui lance l'essai lui ferait lire.
    fn a_part<'c>(&self, commande: &'c mut Command) -> &'c mut Command {
        for (nom, _) in std::env::vars_os() {
            let lu = nom.to_string_lossy().to_uppercase();
            if ["LYDITE_", "CARGO_", "GIT_", "XDG_", "GH_"].iter().any(|debut| lu.starts_with(debut)) {
                commande.env_remove(&nom);
            }
        }
        let leurre = self.dir.join("leurre");
        commande
            .current_dir(self.dir.join("depot"))
            .env("HOME", &leurre)
            .env("CLAUDE_CONFIG_DIR", leurre.join("claude"))
    }

    fn lydite(&self) -> Command {
        let mut commande = Command::new(env!("CARGO_BIN_EXE_lydite"));
        self.a_part(&mut commande)
            .env("LYDITE_DOSSIER", self.dir.join("lydite"))
            .env("LYDITE_CLAUDE", self.dir.join("claude"));
        commande
    }

    /// `lydite launch libre` sur une tâche `a` de ces clés (des lignes du plan), dont la main joue `gestes`. Rend le
    /// code et ce que Lydite a dit.
    fn lancer(&self, cles: &str, gestes: &str) -> (Option<i32>, String) {
        self.lancer_sous("test -f b.txt", cles, gestes)
    }

    /// La même vague, sous cette `preuve`.
    fn lancer_sous(&self, preuve: &str, cles: &str, gestes: &str) -> (Option<i32>, String) {
        fs::write(self.dir.join("gestes"), gestes).unwrap();
        let plan = format!("plan 1\nobjectif : un essai\npreuve : {preuve}\n\ntache a\n{cles}    Fais a.\n");
        fs::write(self.dir.join("essai.plan"), plan).unwrap();
        let sortie = self.lydite().args(["launch", "libre", "--plan"]).arg(self.dir.join("essai.plan")).output();
        let sortie = sortie.unwrap();
        (sortie.status.code(), dit(&sortie))
    }

    /// Ce que la branche de la vague porte à `fichier`.
    fn assemble(&self, fichier: &str) -> String {
        let branche = self.git(&["branch", "--list", "--format=%(refname:short)", "lydite/vague-*"]);
        self.git(&["show", &format!("{branche}:{fichier}")])
    }

    fn fil(&self) -> String {
        fs::read_to_string(self.dir.join("lydite").join("fil.jsonl")).unwrap()
    }

    /// Le nombre de tentatives de toutes les mains.
    fn tentatives(&self) -> usize {
        self.fil().matches(r#""type":"main.debut""#).count()
    }

    /// Rien n'est pris : les deux tentatives sont rouges, elles nomment `fichiers`, et ce qu'ils portent n'est ni dit,
    /// ni au fil, ni dans un commit.
    fn cache_refuse(&self, fichiers: &str, (code, sortie): &(Option<i32>, String)) {
        assert_eq!(*code, Some(1), "{sortie}");
        let dite = format!("hidden from git by the mark `assume-unchanged` or `skip-worktree`: {fichiers}\n");
        assert!(sortie.contains("7026 ") && sortie.contains(&dite), "{sortie}");
        // Remettre le fichier d'abord ; la marque ne s'ôte jamais de ce que la preuve écrit, que le gel prendrait.
        for dite in [
            "if .gitattributes converts it), and leave the mark. Only if the change is part of your task",
            "`git update-index --no-assume-unchanged <file>`, then `git update-index --no-skip-worktree <file>`",
            "If git refuses these commands, say so and stop. Never remove it from a file that your proof writes",
            "If `core.ignoreStat` is true in the git configuration, git sets `assume-unchanged` by itself",
        ] {
            assert!(sortie.contains(dite), "{sortie}");
        }
        assert_eq!(self.tentatives(), 2, "{sortie}");
        for fin in self.fil().lines().filter(|ligne| ligne.contains(r#""type":"main.fin""#)) {
            assert_eq!(
                fin.matches("in the sandbox, and hidden from git by the mark").count(),
                1,
                "dit une fois : {fin}"
            );
        }
        assert!(!sortie.contains(SECRET) && !self.fil().contains(SECRET), "{sortie}");
        assert_eq!(self.git(&["log", "--all", "--format=%h", &format!("-S{SECRET}")]), "", "{sortie}");
        assert_eq!(self.git(&["log", "--branches", "--format=%s"]), "base", "rien n'est figé : {sortie}");
    }
}

impl Essai {
    /// Cent vingt fichiers de plus sous `loin/`, commités : 124 en tout.
    fn beaucoup(&self) {
        for n in 0..120 {
            fs::write(self.dir.join("depot").join("loin").join(format!("{n:03}.txt")), "vieux\n").unwrap();
        }
        self.git(&["add", "-A"]);
        self.git(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "beaucoup"]);
    }
}

impl Drop for Essai {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn dit(sortie: &Output) -> String {
    let (dit, erreur) = (String::from_utf8_lossy(&sortie.stdout), String::from_utf8_lossy(&sortie.stderr));
    format!("code {:?}\nstdout : {dit}\nstderr : {erreur}", sortie.status.code())
}

#[test]
fn ce_qu_une_main_cache_a_git_rougit_sa_tentative_et_n_est_jamais_fige() {
    // Changé, puis effacé, même dans les fichiers de la tâche : la preuve a lu un bac que la branche n'aurait pas eu.
    for marque in MARQUES {
        for geste in [&format!("echo {SECRET} > a.txt"), "rm -f a.txt"] {
            let essai = Essai::neuf(&format!("cache-{marque}"));
            let gestes = format!("git update-index --{marque} a.txt\n{geste}\necho neuf > b.txt\n");
            essai.cache_refuse("\"a.txt\"", &essai.lancer("fichiers : a.txt b.txt\n", &gestes));
        }
    }
}

#[test]
fn la_relance_ote_la_marque_ou_remet_le_fichier_et_son_travail_est_pris() {
    // La seconde tentative trouve la marque où la première l'avait mise, et suit ce que le refus lui dit.
    for marque in MARQUES {
        for (suite, attendu) in [(OTER, "neuf"), (REMETTRE, "vieux")] {
            let essai = Essai::neuf(&format!("relance-{marque}-{attendu}"));
            let gestes = format!(
                "case $entree in\n*7026*) test -z \"$(git status --porcelain a.txt)\" || exit 1\n{suite};;\n*) git \
                 update-index --{marque} a.txt\necho neuf > a.txt\necho neuf > b.txt ;;\nesac\n"
            );
            let (code, sortie) = essai.lancer("fichiers : a.txt b.txt\n", &gestes);
            assert_eq!((code, essai.tentatives()), (Some(0), 2), "{marque}, {attendu} : {sortie}");
            assert_eq!((essai.assemble("a.txt"), essai.assemble("b.txt")), (attendu.into(), "neuf".into()), "{marque}");
        }
    }
}

#[test]
fn un_fichier_mis_a_l_index_puis_cache_se_remet_de_l_index() {
    // `HEAD` n'a pas ce que la main avait mis à l'index, ni un fichier neuf.
    for (marque, fichier) in MARQUES.into_iter().flat_map(|marque| [(marque, "a.txt"), (marque, "neuf.txt")]) {
        let essai = Essai::neuf(&format!("index-{marque}-{fichier}"));
        let gestes = format!(
            "case $entree in\n*7026*) git show :{fichier} > {fichier} ;;\n\
             *) echo voulu > {fichier}; git add {fichier}; git update-index --{marque} {fichier}\n\
             echo {SECRET} > {fichier} ;;\nesac\n"
        );
        let (code, sortie) = essai.lancer("", &gestes);
        assert_eq!((code, essai.tentatives()), (Some(0), 2), "{marque}, {fichier} : {sortie}");
        assert!(essai.fil().contains("(`git show :<file>` gives its content, or"), "{}", essai.fil());
        assert_eq!(essai.assemble(fichier), "voulu", "{marque} : {sortie}");
    }
    // Un fichier que `.gitattributes` convertit n'est pas, au disque, ce que l'index porte.
    for marque in MARQUES {
        let essai = Essai::neuf(&format!("converti-{marque}"));
        fs::write(essai.dir.join("depot/.gitattributes"), "a.txt text eol=crlf\n").unwrap();
        essai.git(&["add", "-A"]);
        essai.git(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "converti"]);
        let gestes = format!(
            "case $entree in\n*7026*) git cat-file --filters :a.txt > a.txt ;;\n\
             *) git update-index --{marque} a.txt; echo {SECRET} > a.txt ;;\nesac\necho neuf > b.txt\n"
        );
        let (code, sortie) = essai.lancer("", &gestes);
        assert_eq!((code, essai.tentatives()), (Some(0), 2), "{marque} : {sortie}");
        assert!(essai.fil().contains("`git cat-file --filters :<file>`"), "{}", essai.fil());
        assert_eq!((essai.assemble("a.txt"), essai.assemble("b.txt")), ("vieux".into(), "neuf".into()), "{sortie}");
    }
}

#[test]
fn une_preuve_rouge_qui_laisse_un_fichier_cache_le_dit_a_la_relance() {
    // Verte, cette preuve remet tout ; rouge, elle s'arrête au milieu. La relance ne s'en doute pas : sans le lire, son
    // bon travail rougirait à son tour, avant sa preuve.
    for marque in MARQUES {
        let essai = Essai::neuf(&format!("milieu-{marque}"));
        let preuve = format!(
            "git update-index --{marque} a.txt && echo local > a.txt && ! grep -q casse b.txt && echo vieux > a.txt && \
             git update-index --no-{marque} a.txt"
        );
        let gestes = format!(
            "if test -e \"$ici/deja\"; then\n  case $entree in *7026*) {REMETTRE} ;; esac\n  echo neuf > b.txt\n\
             else\n  touch \"$ici/deja\"; echo casse > b.txt\nfi\n"
        );
        let (code, sortie) = essai.lancer_sous(&preuve, "fichiers : b.txt\n", &gestes);
        assert_eq!((code, essai.tentatives()), (Some(0), 2), "{marque} : {sortie}");
        assert_eq!((essai.assemble("a.txt"), essai.assemble("b.txt")), ("vieux".into(), "neuf".into()), "{marque}");
        // L'erreur de la preuve reste la première dite.
        let fil = essai.fil();
        let fin = fil.lines().find(|ligne| ligne.contains(r#""type":"main.fin""#)).unwrap();
        assert!(fin.contains("exit status: 1") && fin.find("7026 ") > fin.find("exit status: 1"), "{marque} : {fin}");
    }
}

#[test]
fn ce_que_la_preuve_d_une_tache_cache_a_git_n_entre_pas_dans_la_branche() {
    // Un mot de passe local, écrit par la preuve dans un fichier suivi : elle pose la marque elle-même, ou la main l'a
    // posée avant elle, sans rien changer dessous.
    for marque in MARQUES {
        let marquer = format!("git update-index --{marque} a.txt");
        for (de_la_preuve, de_la_main) in [(format!(" && {marquer}"), ""), (String::new(), marquer.as_str())] {
            let essai = Essai::neuf(&format!("propre-{marque}"));
            let cles = format!("preuve : echo {SECRET} > a.txt{de_la_preuve}\n");
            let vu = essai.lancer(&cles, &format!("{de_la_main}\necho neuf > b.txt\n"));
            // La preuve est au fil, avec ce qu'elle écrit : c'est le plan qui le dit, non le fichier.
            let sans = (vu.0, vu.1.replace(&format!("echo {SECRET}"), ""));
            assert_eq!(sans.0, Some(1), "{}", vu.1);
            assert!(sans.1.contains("7026 ") && sans.1.contains("`skip-worktree`: \"a.txt\"\n"), "{}", vu.1);
            assert!(!sans.1.contains(SECRET), "{}", vu.1);
            assert_eq!(essai.tentatives(), 2, "{}", vu.1);
            assert_eq!(essai.git(&["log", "--branches", "--format=%s"]), "base", "rien n'est figé : {}", vu.1);
        }
    }
}

#[test]
fn ce_qu_une_main_cache_se_juge_avant_que_la_preuve_joue() {
    // La preuve passe grâce à ce que la main a caché, puis le défait : après elle, il n'y a plus rien à voir.
    for marque in MARQUES {
        let essai = Essai::neuf(&format!("avant-{marque}"));
        let joue = essai.dir.join("joue");
        let cles = format!("preuve : grep -q neuf a.txt && echo vieux > a.txt && touch '{}'\n", joue.display());
        let gestes = format!("git update-index --{marque} a.txt\necho neuf > a.txt\necho neuf > b.txt\n");
        essai.cache_refuse("\"a.txt\"", &essai.lancer(&cles, &gestes));
        assert!(!joue.exists(), "{marque} : la preuve n'a pas joué");
    }
}

#[test]
fn une_marque_qui_ne_cache_rien_ne_gene_rien() {
    // Ni le gel, ni le texte exigé d'un fichier marqué, que `git add` refuserait sous `skip-worktree`, ni un fichier
    // que la main a mis à l'index avant de le marquer.
    for marque in MARQUES {
        let essai = Essai::neuf(&format!("rien-{marque}"));
        let cles = "fichiers : a.txt b.txt é.txt\nexact : a.txt : vieux\nexact : é.txt : neuf\n";
        let gestes = format!(
            "echo neuf > b.txt\necho neuf > é.txt\ngit add é.txt\ntouch a.txt\ngit update-index --{marque} a.txt é.txt \
             loin/c.txt\n"
        );
        let (code, sortie) = essai.lancer(cles, &gestes);
        assert_eq!((code, essai.tentatives()), (Some(0), 1), "{marque} : {sortie}");
        for (fichier, attendu) in [("a.txt", "vieux"), ("b.txt", "neuf"), ("é.txt", "neuf"), ("loin/c.txt", "vieux")] {
            assert_eq!(essai.assemble(fichier), attendu, "{marque} : {fichier}");
        }
    }
}

#[test]
fn un_fichier_aux_deux_marques_ou_au_nom_hors_de_l_utf_8_ne_gene_pas_plus() {
    use std::os::unix::ffi::OsStrExt;
    let essai = Essai::neuf("deux");
    fs::write(essai.dir.join("depot").join(std::ffi::OsStr::from_bytes(b"caf\xe9.txt")), "vieux\n").unwrap();
    essai.beaucoup();
    let gestes = "for marque in assume-unchanged skip-worktree; do\n\
                  git ls-files -z | xargs -0 git update-index --$marque\ndone\necho neuf > neuf.txt\n";
    let (code, sortie) = essai.lancer("exact : a.txt : vieux\n", gestes);
    assert_eq!((code, essai.tentatives()), (Some(0), 1), "{sortie}");
    assert_eq!(essai.assemble("neuf.txt"), "neuf");
}

#[test]
fn l_epingle_d_une_autre_tache_ne_couvre_pas_le_refus() {
    // Une épingle rougit d'abord une main dont git ne voit rien, pour en dire la cause ; ici, la cause est la marque.
    let essai = Essai::neuf("epingle");
    let autre = format!("    Fais a.\n\ntache b\ndepend : a\nsha256 : z.txt : {}\n", "0".repeat(64));
    let gestes = format!("git update-index --skip-worktree a.txt\necho {SECRET} > a.txt\n");
    essai.cache_refuse("\"a.txt\"", &essai.lancer(&autre, &gestes));
}

#[test]
fn dans_tout_un_depot_marque_seuls_les_fichiers_changes_se_nomment() {
    let essai = Essai::neuf("tout");
    essai.beaucoup();
    // La relance n'ôte que les deux marques qui cachent quelque chose ; les 122 autres sont encore là.
    let gestes = "case $entree in\n*7026*) test \"$(git ls-files -v | grep -c '^h')\" = 124 || exit 1\n\
                  git update-index --no-assume-unchanged loin/119.txt é.txt ;;\n\
                  *) git ls-files -z | xargs -0 git update-index --assume-unchanged\n\
                  echo neuf > loin/119.txt\necho neuf > é.txt ;;\nesac\n";
    let (code, sortie) = essai.lancer("fichiers : loin/ é.txt\n", gestes);
    assert_eq!((code, essai.tentatives()), (Some(0), 2), "{sortie}");
    let dite = r#"hidden from git by the mark `assume-unchanged` or `skip-worktree`: \"loin/119.txt\", \"é.txt\"\n"#;
    assert!(essai.fil().contains(dite), "{}", essai.fil());
    assert_eq!((essai.assemble("loin/119.txt"), essai.assemble("é.txt")), ("neuf".into(), "neuf".into()));
}

#[test]
fn les_marques_que_le_git_d_une_personne_pose_seul_coutent_une_relance_a_un_bon_travail() {
    // `core.ignoreStat=true` : le git que la main lance marque chaque fichier qu'il met à jour, ici ceux qu'elle remet
    // par `git checkout` et celui qu'elle ajoute, et tait ce qu'elle y change ensuite. Rien ne distingue ces marques de
    // celle qui cache un secret : le refus en dit la cause, et la relance, qui les ôte, passe.
    let essai = Essai::neuf("ignore-stat");
    essai.beaucoup();
    essai.git(&["config", "core.ignoreStat", "true"]);
    let gestes = "case $entree in\n*7026*)\n\
                  case $entree in *'If `core.ignoreStat` is true in the git configuration, '*) ;; *) exit 1 ;; esac\n\
                  git update-index --no-assume-unchanged loin/119.txt é.txt ;;\n\
                  *) rm -r loin\ngit checkout -q -- loin\necho moitie > é.txt\ngit add é.txt\n\
                  test \"$(git ls-files -v loin/119.txt é.txt | grep -c '^h')\" = 2 || exit 1\n\
                  echo neuf > loin/119.txt\necho neuf > é.txt ;;\nesac\n";
    let (code, sortie) = essai.lancer("fichiers : loin/ é.txt\n", gestes);
    assert_eq!((code, essai.tentatives()), (Some(0), 2), "{sortie}");
    for fichier in ["loin/119.txt", "é.txt"] {
        assert_eq!(essai.assemble(fichier), "neuf", "{fichier}");
    }
}

#[test]
fn sous_core_ignore_stat_ce_qu_une_preuve_cache_n_est_ni_fige_ni_pousse() {
    let essai = Essai::neuf("ignore-stat-secret");
    let nu = essai.dir.join("distant.git").display().to_string();
    essai.git(&["config", "core.ignoreStat", "true"]);
    essai.git(&["init", "-q", "--bare", &nu]);
    essai.git(&["remote", "add", "origin", "https://forge.test/p/d"]);
    essai.git(&["config", &format!("url.{nu}.insteadOf"), "https://forge.test/p/d"]);
    essai.git(&["push", "-q", "origin", "main"]);
    // La tâche `a` a cette preuve ; `b`, celle de la vague, et son travail se pousse.
    let cles = format!(
        "preuve : echo {SECRET} > a.txt && git update-index --assume-unchanged a.txt\n    Fais a.\n\ntache b\n"
    );
    fs::write(essai.dir.join("gestes"), "echo neuf > b.txt\n").unwrap();
    let plan = format!("plan 1\nobjectif : un essai\npreuve : test -f b.txt\n\ntache a\n{cles}    Fais b.\n");
    fs::write(essai.dir.join("essai.plan"), plan).unwrap();
    let mut lancement = essai.lydite();
    lancement.args(["launch", "libre", "--pr", "main", "--plan"]).arg(essai.dir.join("essai.plan"));
    let sortie = dit(&lancement.env("LYDITE_GH", "true").output().unwrap());
    assert!(sortie.contains("7026 ") && sortie.contains("`skip-worktree`: \"a.txt\"\n"), "{sortie}");
    assert_eq!(essai.tentatives(), 3, "deux de a, une de b : {sortie}");
    let poussee = essai.git(&["ls-remote", "--heads", "origin", "lydite/*"]);
    assert!(poussee.contains("refs/heads/lydite/vague-"), "{poussee} : {sortie}");
    for depot in [essai.dir.join("depot"), nu.into()] {
        let depot = depot.display().to_string();
        assert_eq!(essai.git(&["-C", &depot, "log", "--all", "--format=%h", &format!("-S{SECRET}")]), "", "{sortie}");
        assert_ne!(essai.git(&["-C", &depot, "log", "--all", "--format=%h", "-Sneuf"]), "", "{sortie}");
    }
}

#[test]
fn ce_qu_une_preuve_cache_dans_la_copie_de_la_vague_n_y_reste_pas_pour_la_suivante() {
    for marque in MARQUES {
        // La tâche `a` ajoute un outil que la preuve de la vague joue, et qui cache un changement dans sa copie. Verte,
        // cette preuve ne passe à la fusion de `b` que si ce reste y est encore : la branche ne l'a pas.
        let outil = format!("echo 'git update-index --{marque} a.txt; echo local > a.txt' > outil.sh");
        let verte = "if grep -q neuf b.txt; then grep -q local a.txt; elif test -e outil.sh; then sh outil.sh; fi";
        // Rouge, elle laisse de même un fichier que `a` a changé, et que le retour doit remettre comme avant elle : git
        // refuse de remettre un fichier marqué quand les deux commits en diffèrent. Le travail de `b` est bon.
        let rouge = "if test -e outil.sh; then sh outil.sh; exit 1; fi";
        let refusee = r#"grep -q '"type":"vague.refus"' "$ici/lydite/fil.jsonl""#;
        let apres = format!("n=0; until {refusee} || [ $n -gt 400 ]; do n=$((n+1)); sleep 0.1; done");
        for (preuve, depend, fichier) in [(verte, "depend : a\n", "b.txt"), (rouge, "", "a.txt")] {
            let essai = Essai::neuf(&format!("reste-{marque}-{}", depend.len()));
            let attendre = if depend.is_empty() { apres.as_str() } else { ":" };
            let sien = if depend.is_empty() { "echo de-a > a.txt" } else { ":" };
            let gestes = format!(
                "case $entree in\n*'Fais un.'*) {outil}; {sien} ;;\n*) {attendre}; echo neuf > {fichier} ;;\nesac\n"
            );
            let deux = format!(
                "preuve : test -e outil.sh\n    Fais un.\n\ntache b\n{depend}preuve : grep -q neuf {fichier}\n"
            );
            let (code, sortie) = essai.lancer_sous(preuve, &deux, &gestes);
            assert_eq!((code, essai.tentatives()), (Some(1), 2), "{marque}, {fichier} : {sortie}");
            assert_eq!(sortie.matches("refused (7008)").count(), 1, "{marque}, {fichier} : {sortie}");
            let pris = if depend.is_empty() { "neuf" } else { "vieux" };
            assert_eq!(essai.assemble(fichier), pris, "{marque}, {fichier} : {sortie}");
        }
    }
}

#[test]
fn des_copies_sans_plan_se_jugent_de_meme() {
    let essai = Essai::neuf("copie");
    let gestes = format!("git update-index --skip-worktree a.txt\necho {SECRET} > a.txt\necho neuf > b.txt\n");
    fs::write(essai.dir.join("gestes"), gestes).unwrap();
    let sortie = essai.lydite().args(["launch", "libre", "Fais a."]).output().unwrap();
    essai.cache_refuse("\"a.txt\"", &(sortie.status.code(), dit(&sortie)));
}

#[test]
fn le_relecteur_et_la_correction_se_jugent_de_meme() {
    // Le relecteur cache un changement, qu'il ait écrit ou non son fichier, puis le remet à sa relance ; la correction
    // en cache un à ses deux tentatives.
    for oublie in ["false", "true"] {
        let essai = Essai::neuf(&format!("relecture-{oublie}"));
        let gestes = format!(
            r#"case $entree in
*REMARQUES.lydite*)
  printf 'remarques 2\n\nremarque 1\nfichier : b.txt\nbloquante : oui\n    A corriger.\n' > REMARQUES.lydite
  printf '\nrejoue\n    Vert.\n\nnon rejoue\n    Rien.\n' >> REMARQUES.lydite
  case $entree in
  *7026*) echo vieux > a.txt; touch "$ici/remis" ;;
  *) git update-index --skip-worktree a.txt; echo {SECRET} > a.txt; {oublie} && rm REMARQUES.lydite ;;
  esac ;;
*"Corrige au plus petit"*)
  touch "$ici/corrige"
  echo corrige > b.txt; git update-index --skip-worktree a.txt; echo {SECRET} > a.txt ;;
*) echo neuf > b.txt ;;
esac
"#
        );
        let (code, sortie) = essai.lancer("critique : oui\n", &gestes);
        assert_eq!(code, Some(1), "{sortie}");
        assert!(essai.dir.join("remis").exists(), "la relance du relecteur reçoit le refus : {sortie}");
        // Rien de lui ne se commite que son fichier : le texte d'une main de tâche lui mentirait.
        let fil = essai.fil();
        let du_relecteur = fil.lines().find(|ligne| ligne.contains("You write only the file that you are asked for"));
        assert!(du_relecteur.is_some_and(|fin| !fin.contains("Lydite then commits")), "{fil}");
        assert!(sortie.contains("7017 ") && sortie.contains("7026 ") && sortie.contains("\"a.txt\""), "{sortie}");
        // Une main, deux tentatives du relecteur, deux de la correction.
        assert!(essai.dir.join("corrige").exists() && essai.tentatives() == 5, "{sortie}");
        assert_eq!(essai.git(&["log", "--all", "--format=%h", &format!("-S{SECRET}")]), "", "{sortie}");
        assert!(!sortie.contains(SECRET) && !essai.fil().contains(SECRET), "{sortie}");
    }
}

#[test]
fn rehearse_refuse_une_preuve_qui_cache_un_changement() {
    // Sans main ni clé : le plan se corrige avant qu'on paie.
    let essai = Essai::neuf("rehearse");
    essai.git(&["checkout", "-q", "-b", "reference"]);
    fs::write(essai.dir.join("depot").join("b.txt"), "neuf\n").unwrap();
    essai.git(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-a", "-m", "a"]);
    essai.git(&["checkout", "-q", "main"]);
    let preuve = format!("echo {SECRET} > a.txt && git update-index --skip-worktree a.txt");
    let plan =
        format!("plan 1\nobjectif : un essai\npreuve : test -f b.txt\n\ntache a\npreuve : {preuve}\n    Fais a.\n");
    fs::write(essai.dir.join("essai.plan"), plan).unwrap();
    let mut epreuve = essai.lydite();
    epreuve.args(["rehearse", "libre", "--reference", "reference", "--plan"]).arg(essai.dir.join("essai.plan"));
    let sortie = epreuve.output().unwrap();
    let dite = dit(&sortie);
    assert_eq!(sortie.status.code(), Some(1), "{dite}");
    assert!(dite.contains("7026 ") && dite.contains("`skip-worktree`: \"a.txt\"") && !dite.contains(SECRET), "{dite}");
}

#[test]
fn un_fichier_que_la_preuve_change_et_cache_a_git_arrete_la_vague_avant_toute_main() {
    // Chaque main joue cette preuve dans son bac : le fichier y passerait pour son travail, hors des siens.
    for marque in MARQUES {
        let essai = Essai::neuf(&format!("preuve-{marque}"));
        let preuve = format!("git update-index --{marque} a.txt && echo local > a.txt && test -f b.txt");
        let (code, sortie) = essai.lancer_sous(&preuve, "fichiers : b.txt\n", "echo neuf > b.txt\n");
        assert_eq!(code, Some(2), "{marque} : {sortie}");
        assert!(sortie.contains("lydite : 6022 ") && sortie.contains("files in its copy: \"a.txt\""), "{sortie}");
        // Ce qu'elle cache peut être un mot de passe : le conseil n'est pas de le commiter.
        let dite = "Never commit what it hides from git with `assume-unchanged` or `skip-worktree`";
        assert!(sortie.contains(dite) && sortie.contains("without such a mark"), "{sortie}");
        essai.rien_n_est_parti(&sortie);
    }
    // De même un fichier que le dépôt laisse dehors, en `sparse-checkout`, et que la preuve écrit.
    for attendus in ["false", "true"] {
        let essai = Essai::a_part_de_loin("preuve", attendus);
        let preuve = "echo local > loin/c.txt && test -f b.txt";
        let (code, sortie) = essai.lancer_sous(preuve, "fichiers : b.txt\n", "echo neuf > b.txt\n");
        assert_eq!(code, Some(2), "{attendus} : {sortie}");
        assert!(sortie.contains("lydite : 6022 ") && sortie.contains("files in its copy: \"loin/c.txt\""), "{sortie}");
        essai.rien_n_est_parti(&sortie);
    }
}

impl Essai {
    /// Aucune main n'est partie, et rien ne reste de la vague : ni copie, ni branche.
    fn rien_n_est_parti(&self, sortie: &str) {
        let fil = fs::read_to_string(self.dir.join("lydite").join("fil.jsonl")).unwrap_or_default();
        assert!(!fil.contains("main.debut"), "{sortie}");
        assert_eq!(self.git(&["worktree", "list"]).lines().count(), 1, "{sortie}");
        assert_eq!(self.git(&["branch", "--list", "lydite/*"]), "", "{sortie}");
    }

    /// Un dépôt en `sparse-checkout`, qui laisse dehors `loin/`, sous ce `sparse.expectFilesOutsideOfPatterns`.
    fn a_part_de_loin(nom: &str, attendus: &str) -> Essai {
        let essai = Essai::neuf(&format!("{nom}-{attendus}"));
        essai.git(&["sparse-checkout", "init", "--cone"]);
        essai.git(&["config", "sparse.expectFilesOutsideOfPatterns", attendus]);
        essai
    }
}

/// Chaque geste sur `loin/`, que le dépôt laisse dehors, et ce que la branche doit en porter.
const CAS: [(&str, &str, &str); 5] = [
    ("créé", "echo neuf > loin/d.txt", "A\tloin/d.txt"),
    ("changé", "echo neuf > loin/c.txt", "M\tloin/c.txt"),
    ("effacé", "rm -f loin/c.txt", "D\tloin/c.txt"),
    ("créé puis retiré", "echo neuf > loin/d.txt; rm loin/d.txt", ""),
    ("changé puis remis", "echo neuf > loin/c.txt; echo vieux > loin/c.txt", ""),
];

impl Essai {
    /// Un plan entier, écrit tel quel.
    fn lancer_le_plan(&self, plan: &str, gestes: &str) -> (Option<i32>, String) {
        fs::write(self.dir.join("gestes"), gestes).unwrap();
        fs::write(self.dir.join("essai.plan"), plan).unwrap();
        let sortie = self.lydite().args(["launch", "libre", "--plan"]).arg(self.dir.join("essai.plan")).output();
        let sortie = sortie.unwrap();
        (sortie.status.code(), dit(&sortie))
    }

    /// Ce que la branche de la vague change à la base.
    fn change(&self) -> String {
        let branche = self.git(&["branch", "--list", "--format=%(refname:short)", "lydite/vague-*"]);
        self.git(&["diff", "--name-status", "--no-renames", "main", &branche])
    }
}

#[test]
fn hors_de_ce_que_le_depot_extrait_tout_se_fige_comme_ailleurs() {
    for attendus in ["false", "true"] {
        for (nom, geste, attendu) in CAS {
            let voulu = format!("M\tb.txt\n{attendu}").trim_end().to_string();
            let main = "test -e loin/c.txt || exit 1\necho neuf > b.txt\n".to_string();
            let en_tete = "plan 1\nobjectif : un essai\npreuve : test -f b.txt\n";
            for (qui, plan, gestes) in [
                ("la main", format!("{en_tete}\ntache a\n    Fais a.\n"), format!("{main}{geste}\n")),
                ("sa preuve", format!("{en_tete}\ntache a\npreuve : {geste}\n    Fais a.\n"), main.clone()),
                ("la mise en forme", format!("{en_tete}forme : {geste}\n\ntache a\n    Fais a.\n"), main.clone()),
            ] {
                let essai = Essai::a_part_de_loin("cas", attendus);
                let (code, sortie) = essai.lancer_le_plan(&plan, &gestes);
                assert_eq!((code, essai.change()), (Some(0), voulu.clone()), "{qui}, {nom}, {attendus} : {sortie}");
                if let Some((_, fichier)) = attendu.split_once('\t').filter(|(statut, _)| *statut != "D") {
                    assert_eq!(essai.assemble(fichier), "neuf", "{qui}, {nom}, {attendus} : {sortie}");
                }
                assert_eq!(essai.git(&["status", "--porcelain"]), "", "{qui}, {nom}");
                assert!(!essai.dir.join("depot/loin").exists(), "le dépôt de la personne garde ce qu'il extrait");
            }
            // Apporté par une fusion : le bac de la tâche d'après et la preuve de la vague le lisent.
            let essai = Essai::a_part_de_loin("fusion", attendus);
            let vu = match nom {
                "créé" => "grep -q neuf loin/d.txt",
                "changé" => "grep -q neuf loin/c.txt",
                "effacé" => "! test -e loin/c.txt",
                _ => "grep -q vieux loin/c.txt && ! test -e loin/d.txt",
            };
            let plan = format!(
                "plan 1\nobjectif : un essai\npreuve : if grep -q neuf b.txt; then {vu}; fi\n\ntache a\npreuve : :\n\
                 \x20   Fais un.\n\ntache b\ndepend : a\n    Fais deux.\n"
            );
            let gestes = format!(
                "case $entree in\n*'Fais un.'*) {geste}; echo un > a.txt ;;\n\
                 *) {vu} && echo neuf > b.txt ;;\nesac\n"
            );
            let (code, sortie) = essai.lancer_le_plan(&plan, &gestes);
            let voulu = format!("M\ta.txt\n{voulu}");
            assert_eq!((code, essai.change()), (Some(0), voulu), "une fusion, {nom}, {attendus} : {sortie}");
        }
        // Deux travaux hors de ce que le dépôt extrait, verts chacun, qui ne cassent qu'ensemble.
        let essai = Essai::a_part_de_loin("ensemble", attendus);
        let gestes = "case $entree in\n*'Fais un.'*) echo x > loin/x.txt ;;\n*) echo y > loin/y.txt ;;\nesac\n";
        let ensemble = "! { test -e loin/x.txt && test -e loin/y.txt; }";
        let (code, sortie) = essai.lancer_sous(ensemble, "    Fais un.\n\ntache b\n", gestes);
        assert_eq!(code, Some(1), "{attendus} : {sortie}");
        assert_eq!(sortie.matches("refused (7008)").count(), 1, "{attendus} : {sortie}");
        assert!(["A\tloin/x.txt", "A\tloin/y.txt"].contains(&essai.change().as_str()), "{attendus} : {sortie}");
        // Un secret caché là par une marque suit la règle commune : aucune n'y est de git.
        for marque in MARQUES {
            let essai = Essai::a_part_de_loin("cache", attendus);
            let gestes = format!("git update-index --{marque} loin/c.txt\necho {SECRET} > loin/c.txt\n");
            essai.cache_refuse("\"loin/c.txt\"", &essai.lancer("", &gestes));
        }
    }
}

#[test]
fn chaque_copie_est_entiere_et_le_depot_de_la_personne_ne_change_pas() {
    // La main, le relecteur, la correction et la seconde relecture ont `loin/`, et chaque preuve note si elle l'a : sur
    // la base, dans chaque bac, pour le rouge d'abord, dans la copie de la vague, et sous `rehearse`.
    let gestes = r#"test -e loin/c.txt || exit 1
case $entree in
*REMARQUES.lydite*)
  echo relecteur >> "$ici/joues"
  echo 'remarques 2' > REMARQUES.lydite
  test -e "$ici/corrige" ||
    printf '\nremarque 1\nfichier : b.txt\nbloquante : oui\n    A corriger.\n' >> REMARQUES.lydite
  printf '\nrejoue\n    Vert.\n\nnon rejoue\n    Rien.\n' >> REMARQUES.lydite ;;
*"Corrige au plus petit"*) echo correction >> "$ici/joues"; touch "$ici/corrige"; echo corrige > b.txt ;;
*) echo main >> "$ici/joues"; echo neuf > b.txt; echo '! grep -q vieux b.txt' > essai.sh ;;
esac
"#;
    for attendus in ["false", "true"] {
        let essai = Essai::a_part_de_loin("entiere", attendus);
        let (avant, vus) = (essai.de_la_personne(), essai.dir.join("vus"));
        let preuve = format!(
            "cat loin/c.txt >> {0} || echo absent >> {0}; if test -e essai.sh; then sh essai.sh; fi",
            vus.display()
        );
        // Combien de preuves ont été jouées depuis la dernière lecture, si toutes ont lu le fichier.
        let preuves = || {
            let lu = fs::read_to_string(&vus).unwrap();
            fs::remove_file(&vus).unwrap();
            assert!(lu.lines().all(|ligne| ligne == "vieux"), "{attendus} : {lu}");
            lu.lines().count()
        };
        let (code, sortie) = essai.lancer_sous(&preuve, "critique : oui\nred : essai.sh\n", gestes);
        assert_eq!(code, Some(0), "{attendus} : {sortie}");
        let joues = fs::read_to_string(essai.dir.join("joues")).unwrap();
        assert_eq!(joues, "main\nrelecteur\ncorrection\nrelecteur\n", "{attendus} : {sortie}");
        // La base, le bac, le rouge d'abord et la fusion ; puis la base, le bac et la fusion de la correction.
        assert_eq!(preuves(), 7, "{attendus} : {sortie}");
        let branche = essai.git(&["branch", "--list", "--format=%(refname:short)", "lydite/vague-*"]);
        let derniere = branche.lines().next_back().unwrap();
        assert_eq!(essai.git(&["diff", "--name-status", "main", derniere]), "M\tb.txt\nA\tessai.sh", "{sortie}");
        assert_eq!(essai.git(&["show", &format!("{derniere}:b.txt")]), "corrige", "{attendus} : {sortie}");
        let mut epreuve = essai.lydite();
        epreuve.args(["rehearse", "libre", "--reference", branche.lines().next_back().unwrap(), "--plan"]);
        let sortie = epreuve.arg(essai.dir.join("essai.plan")).output().unwrap();
        assert_eq!(sortie.status.code(), Some(0), "{}", dit(&sortie));
        assert_eq!(preuves(), 4, "{attendus} : {}", dit(&sortie));
        assert_eq!(essai.de_la_personne(), avant, "{attendus}");
    }
}

impl Essai {
    /// Ce que le dépôt de la personne a à elle : sa configuration, sa zone, son index, son dossier et sa branche.
    fn de_la_personne(&self) -> Vec<String> {
        let git = self.dir.join("depot/.git");
        let mut vus: Vec<String> = ["config", "config.worktree", "info/sparse-checkout", "index", "HEAD"]
            .iter()
            .map(|nom| format!("{nom} : {:?}", fs::read(git.join(nom)).map_err(|e| e.kind())))
            .collect();
        let mut noms: Vec<_> = fs::read_dir(self.dir.join("depot"))
            .unwrap()
            .map(|nom| format!("{:?}", nom.unwrap().file_name()))
            .collect();
        noms.sort();
        vus.extend(noms);
        vus.push(self.git(&["status", "--porcelain", "--branch"]));
        vus
    }
}

#[test]
fn une_main_qui_remet_la_zone_dans_son_bac_ne_donne_jamais_un_vert_a_tort() {
    // Sans le mur, le git d'une main lit la configuration du dépôt. S'il remet la zone, il retire `loin/` et le marque,
    // un effacement que git tait : 7026, que la relance répare. Les gestes de tous les jours ne la remettent
    // pas ; si un git le faisait, la branche serait juste de même.
    let entrer = "echo x > loin/c.txt && git -c core.sparseCheckout=false add loin/c.txt";
    let commiter = "git -c user.name=t -c user.email=t@t commit -q -m x";
    for geste in [
        "git sparse-checkout reapply",
        "git reset -q --hard",
        "echo x > a.txt && git stash -q && git stash pop -q && git checkout -q -- a.txt",
        "echo x > loin/c.txt && git stash -q && git stash drop -q",
        "git checkout -q --detach main && git read-tree -mu HEAD",
        &format!("{entrer} && git reset -q --hard"),
        &format!("{entrer} && {commiter} && git reset -q --hard HEAD~1"),
        &format!("{entrer} && {commiter} && git checkout -q HEAD~1"),
    ] {
        let essai = Essai::a_part_de_loin("remet", "false");
        let gestes = format!(
            "case $entree in\n\
             *7026*) mkdir -p loin; git show :loin/c.txt > loin/c.txt; touch \"$ici/cache\" ;;\n\
             *) {{ {geste}; }} || touch \"$ici/rate\" ;;\nesac\necho neuf > b.txt\n"
        );
        let (code, sortie) = essai.lancer("", &gestes);
        assert!(!essai.dir.join("rate").exists(), "{geste} échoue : {sortie}");
        let remise = geste.contains("reapply");
        assert_eq!((code, essai.tentatives()), (Some(0), if remise { 2 } else { 1 }), "{geste} : {sortie}");
        assert_eq!(essai.dir.join("cache").exists(), remise, "{geste} : {sortie}");
        assert_eq!(essai.change(), "M\tb.txt", "{geste} : {sortie}");
    }
}

#[test]
fn dans_un_clone_partiel_les_fichiers_se_cherchent_avant_toute_main_ou_la_vague_ne_part_pas() {
    let essai = Essai::neuf("partiel");
    fs::write(essai.dir.join("depot/loin/c.txt"), "au loin\n").unwrap();
    essai.git(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qam", "loin"]);
    let (source, depot) = (essai.dir.join("source"), essai.dir.join("depot"));
    essai.git(&["config", "uploadpack.allowFilter", "true"]);
    let base = essai.git(&["rev-parse", "HEAD"]);
    fs::rename(&depot, &source).unwrap();
    fs::create_dir(&depot).unwrap();
    let url = format!("file://{}", source.display());
    essai.git(&["clone", "-q", "--filter=blob:none", "--sparse", &url, "."]);
    let manque = || essai.git(&["rev-list", "--objects", "--missing=print", "HEAD"]).matches('?').count();
    assert_eq!((essai.git(&["rev-parse", "HEAD"]), manque()), (base, 1), "seul loin/c.txt manque");
    // Le distant ne répond pas : rien ne part, et rien ne reste.
    fs::rename(&source, essai.dir.join("ailleurs")).unwrap();
    let gestes = "test -e loin/c.txt && echo neuf > b.txt\n";
    let avant = essai.de_la_personne();
    let (code, sortie) = essai.lancer("", gestes);
    assert_eq!(code, Some(2), "{sortie}");
    assert!(sortie.contains("lydite : 6006 ") && sortie.contains("worktree add"), "{sortie}");
    essai.rien_n_est_parti(&sortie);
    assert_eq!(essai.de_la_personne(), avant);
    // Il répond : la copie est entière.
    fs::rename(essai.dir.join("ailleurs"), &source).unwrap();
    let (code, sortie) = essai.lancer("", gestes);
    assert_eq!((code, manque(), essai.assemble("b.txt")), (Some(0), 0, "neuf".into()), "{sortie}");
}
