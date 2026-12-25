//! Les essais de l'épreuve d'un plan, sans cargo ni vraie main : les preuves sont des commandes que `cmd` et `sh`
//! lisent de même, sauf celles qui disent `cfg!(windows)`. Chacun joue de vrais bacs dans un dépôt à lui, sous le
//! dossier temporaire du système.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::Epreuve;
use crate::branchements::git::{faire, geste};
use crate::coeur::empreinte::{hex, sha256};
use crate::coeur::erreur::Refus;
use crate::coeur::plan::{Mode, Plan};
use crate::coeur::profil::{self, Profil};
use crate::conduite::lancer::Posee;
use crate::essais::{avec_mur_demande, ecrire, effacer, lancer_sur, main_qui_copie, pour_sh, racine, script};

const DELAI: Duration = Duration::from_secs(300);

/// Un dépôt neuf, sa base, et un dossier de Lydite que rien n'a encore créé.
struct Banc {
    dir: PathBuf,
    depot: PathBuf,
    dossier: PathBuf,
    base: String,
}

/// Un geste de git tel que Lydite les fait : sans les crochets, la signature ni les variables de dépôt de qui lance
/// l'essai.
fn git(dir: &Path, args: &[&str]) -> String {
    faire(geste(dir, args)).unwrap().trim().to_string()
}

impl Banc {
    fn neuf(nom: &str, fichiers: &[(&str, &str)]) -> Banc {
        let dir = racine(nom);
        let (depot, dossier) = (dir.join("depot"), dir.join("lydite"));
        fs::create_dir_all(&depot).unwrap();
        git(&depot, &["init", "-q", "-b", "main"]);
        let mut banc = Banc { dir, depot, dossier, base: String::new() };
        banc.base = banc.commit("base", fichiers);
        banc
    }

    /// Un commit de plus sur la tête du dépôt ; un contenu vide ôte le fichier. Rend son sha.
    fn commit(&self, titre: &str, fichiers: &[(&str, &str)]) -> String {
        for (nom, contenu) in fichiers {
            if contenu.is_empty() {
                fs::remove_file(self.depot.join(nom)).unwrap();
            } else {
                ecrire(&self.depot, nom, contenu);
            }
        }
        // `-f` : un fichier que le dépôt ignore entre aussi dans la référence.
        git(&self.depot, &["add", "-A", "-f"]);
        git(&self.depot, &["commit", "-q", "-m", titre]);
        git(&self.depot, &["rev-parse", "HEAD"])
    }

    /// Joue l'épreuve de ce plan, qui pose les fichiers `poses` (tâche, chemin, contenu), et rend son issue et ses
    /// lignes. L'id de l'épreuve et les secondes y sont masqués. Rien ne reste d'elle, quelle que soit son issue : ni
    /// bac, ni branche, ni fichier.
    fn jouer(&self, plan: &str, poses: &[(&str, &str, &str)], reference: &str) -> (Result<bool, Refus>, String) {
        self.jouer_sous(&Profil::faux(vec!["jamais-lancee".into()], DELAI), plan, poses, reference)
    }

    fn jouer_sous(
        &self,
        profil: &Profil,
        plan: &str,
        poses: &[(&str, &str, &str)],
        reference: &str,
    ) -> (Result<bool, Refus>, String) {
        let plan = Plan::lire_en(plan.as_bytes(), Mode::Main).unwrap().0;
        let poses: Vec<Posee> = poses
            .iter()
            .map(|(tache, fichier, octets)| Posee {
                tache: tache.to_string(),
                fichier: fichier.to_string(),
                octets: octets.as_bytes().to_vec(),
            })
            .collect();
        let mut lignes = String::new();
        let epreuve = Epreuve {
            depot: &self.depot,
            dossier: &self.dossier,
            profil,
            plan: &plan,
            poses: &poses,
            base: &self.base,
            reference,
        };
        let issue = epreuve.jouer(&mut |ligne| {
            lignes.push_str(&masquer(ligne));
            lignes.push('\n');
        });
        assert_eq!(git(&self.depot, &["worktree", "list", "--porcelain"]).matches("worktree ").count(), 1, "{lignes}");
        assert_eq!(git(&self.depot, &["branch", "--list", "lydite/*"]), "", "{lignes}");
        assert_eq!(restes(&self.dossier), Vec::<PathBuf>::new(), "{lignes}");
        (issue, lignes)
    }
}

/// Les fichiers qui restent sous `dossier`, à toute profondeur ; un dossier vide n'en est pas un.
fn restes(dossier: &Path) -> Vec<PathBuf> {
    let mut trouves = Vec::new();
    for entree in fs::read_dir(dossier).into_iter().flatten() {
        let chemin = entree.unwrap().path();
        if chemin.is_dir() { trouves.extend(restes(&chemin)) } else { trouves.push(chemin) }
    }
    trouves
}

/// La ligne sans ce qui change d'un jeu à l'autre : `rehearsal-<id>` et `(<n> s)`.
fn masquer(ligne: &str) -> String {
    if let Some((_, suite)) = ligne.strip_prefix("rehearsal-").and_then(|suite| suite.split_once(' ')) {
        return format!("rehearsal-ID {suite}");
    }
    match ligne.rsplit_once(" (") {
        Some((debut, fin)) if fin.ends_with(" s)") => format!("{debut} (N s)"),
        _ => ligne.to_string(),
    }
}

/// Une preuve : `texte` est dans un de ces fichiers du bac, suivi par git ou non.
fn contient(texte: &str, fichiers: &str) -> String {
    format!("git grep -q -G --untracked -e {texte} -- {fichiers}")
}

/// La même, qui écrit quatorze lignes quand elle rougit : les nombres de 1 à 13, puis l'essai `nom`.
fn essai(nom: &str, texte: &str, fichiers: &str) -> String {
    let nombres: String = (1..14).map(|n| format!("echo {n}&& ")).collect();
    format!("{} || ({nombres}echo test {nom} ... FAILED&& exit 1)", contient(texte, fichiers))
}

/// Les douze dernières de ces lignes, telles que l'épreuve les montre.
fn fin_de(nom: &str) -> String {
    (3..14).map(|n| format!("  {n}\n")).chain([format!("  test {nom} ... FAILED\n")]).collect()
}

/// Une ligne `place` du plan pour ce contenu.
fn place(fichier: &str, contenu: &str) -> String {
    format!("place : {fichier} : {}\n", hex(&sha256(contenu.as_bytes())))
}

/// Un plan : la preuve de la vague, puis ses tâches, déjà écrites.
fn plan(preuve: &str, taches: &[String]) -> String {
    format!("plan 1\nobjectif : un essai\npreuve : {preuve}\n\n{}", taches.join("\n"))
}

/// Une tâche : son id, ses clés (une par ligne), et un objectif.
fn tache(id: &str, cles: &str) -> String {
    format!("tache {id}\n{cles}    Fais {id}.\n")
}

#[test]
fn l_epreuve_dit_chaque_pas_et_les_taches_qui_suivent_un_rouge_se_jouent() {
    let vieux = [("six.txt", "vieux\n"), ("vitrine.txt", "vieux\n"), ("gel.txt", "vieux\n")];
    let banc = Banc::neuf("epreuve-lignes", &vieux);
    let page = "la page\n";
    let reference = banc.commit(
        "reference",
        &[
            ("six.txt", "neuf\n"),
            ("vitrine.txt", "neuf\n"),
            ("module.txt", "neuf\n"),
            ("gel.txt", "neuf\n"),
            ("essai.txt", "un essai\n"),
            ("page.txt", page),
        ],
    );
    let plan = plan(
        &contient(".", "six.txt"),
        &[
            tache("six", &format!("fichiers : six.txt\npreuve : {}\n", essai("six", "neuf", "six.txt"))),
            tache("vitrine", "fichiers : vitrine.txt\nexact : vitrine.txt : six_pas\n"),
            tache("module", "depend : vitrine\nfichiers : module.txt\n"),
            tache(
                "gel",
                &format!(
                    "fichiers : gel.txt essai.txt\nred : essai.txt\npreuve : {}\n",
                    essai("gel", "neuf", "gel.txt")
                ),
            ),
            tache("page", &format!("fichiers : page.txt\n{}", place("page.txt", page))),
        ],
    );
    let (issue, lignes) = banc.jouer(&plan, &[("page", "page.txt", page)], &reference);
    let (base, fin_de_six, fin_de_gel) = (&banc.base, fin_de("six"), fin_de("gel"));
    let attendu = format!(
        "rehearsal-ID · base {base} · reference {reference}\n\
         base: the plan's proof is green (N s)\n\
         six: its proof is red before the task:\n\
         {fin_de_six}\
         six: its proof is green (N s)\n\
         six: merged, the plan's proof is green and so is 1 other proof (N s)\n\
         vitrine: its proof is the plan's, already green before the task\n\
         vitrine: its proof is green (N s)\n\
         vitrine: red: the text that the plan requires is missing from vitrine.txt: six_pas\n\
         module: skipped, it depends on vitrine\n\
         gel: its proof is green (N s)\n\
         gel: red first, with only essai.txt:\n\
         {fin_de_gel}\
         gel: merged, the plan's proof is green and so are 2 other proofs (N s)\n\
         page: its proof is the plan's, already green before the task\n\
         page: the reference adds nothing beyond its placed files\n\
         page: its proof is green (N s)\n\
         page: merged, the plan's proof is green and so are 2 other proofs (N s)\n\
         3 of 5 tasks pass; already green before the task: page; the reference adds nothing beyond \
         the placed files: page\n"
    );
    assert_eq!(lignes, attendu);
    assert!(!issue.unwrap());
    effacer(&banc.dir);
}

#[test]
fn une_preuve_deja_verte_avant_la_tache_se_dit_et_se_redit_sans_faire_echouer() {
    let banc = Banc::neuf("epreuve-verte", &[("a.txt", "vieux\n")]);
    let reference = banc.commit("reference", &[("a.txt", "neuf\n")]);
    // La preuve de `a` cherche un `e`, que `vieux` porte aussi : elle ne montre rien de son travail.
    let cles = format!("fichiers : a.txt\nred : declared\npreuve : {}\n", contient("e", "a.txt"));
    let (issue, lignes) = banc.jouer(&plan(&contient(".", "a.txt"), &[tache("a", &cles)]), &[], &reference);
    let base = &banc.base;
    let attendu = format!(
        "rehearsal-ID · base {base} · reference {reference}\n\
         base: the plan's proof is green (N s)\n\
         a: `red : declared` is not played: only a hand names its test file\n\
         a: its proof is already green before the task\n\
         a: its proof is green (N s)\n\
         a: merged, the plan's proof is green and so is 1 other proof (N s)\n\
         1 of 1 tasks pass; already green before the task: a\n"
    );
    assert_eq!(lignes, attendu);
    assert!(issue.unwrap());
    effacer(&banc.dir);
}

#[test]
fn une_dependante_part_de_la_tete_et_une_independante_de_la_base() {
    let banc = Banc::neuf("epreuve-departs", &[("a.txt", "vieux\n")]);
    let travail = [("a.txt", "neuf\n"), ("b.txt", "neuf\n"), ("c.txt", "neuf\n"), ("a[.]txt", "neuf\n")];
    let reference = banc.commit("reference", &travail);
    // `b`, écrite avant `a`, dont elle dépend, a besoin de son travail ; `c`, qui n'en dépend pas, ne le voit pas, même
    // si git lirait un de ses fichiers, `a[.]txt`, comme un motif qui prend `a.txt`.
    let preuve_de_b = format!("{} && {}", contient("neuf", "a.txt"), contient("neuf", "b.txt"));
    // La preuve de `c` est rejouée sur la tête, où `a.txt` est neuf : elle y tient par sa seconde branche, qui ne lit
    // que le suivi, et `c.txt` n'est commité que sur la tête. Dans son bac (`a.txt` vieux, `c.txt` neuf, non suivi),
    // elle tient par la première. Un bac de `c` posé par erreur sur la tête n'a pas `c.txt` suivi : elle y rougirait ;
    // et un bac qui verrait le travail de `a` par le motif `a[.]txt` n'aurait pas `a.txt` vieux : de même.
    let preuve_de_c =
        format!("({} && {}) || (git grep -q -e neuf -- c.txt)", contient("vieux", "a.txt"), contient("neuf", "c.txt"));
    let plan = plan(
        &contient(".", "a.txt"),
        &[
            tache("b", &format!("depend : a\nfichiers : b.txt\npreuve : {preuve_de_b}\n")),
            tache("a", "fichiers : a.txt\n"),
            tache("c", &format!("fichiers : c.txt a[.]txt\npreuve : {preuve_de_c}\n")),
        ],
    );
    let (issue, lignes) = banc.jouer(&plan, &[], &reference);
    assert!(issue.unwrap(), "{lignes}");
    assert!(lignes.ends_with("\n3 of 3 tasks pass; already green before the task: a\n"), "{lignes}");
    effacer(&banc.dir);
}

#[test]
fn deux_taches_vertes_seules_et_rouges_ensemble_sont_un_7008() {
    let banc = Banc::neuf("epreuve-ensemble", &[("a.txt", "vieux\n"), ("b.txt", "vieux\n")]);
    let reference = banc.commit("reference", &[("a.txt", "neuf\n"), ("b.txt", "neuf\n")]);
    // La preuve du plan veut qu'un des deux fichiers soit resté vieux.
    let taches = [tache("a", "fichiers : a.txt\n"), tache("b", "fichiers : b.txt\n")];
    let (issue, lignes) = banc.jouer(&plan(&contient("vieux", "a.txt b.txt"), &taches), &[], &reference);
    assert!(!issue.unwrap(), "{lignes}");
    assert!(lignes.contains("a: merged, ") && lignes.contains("b: red: refusée (7008"), "{lignes}");
    effacer(&banc.dir);
}

#[test]
fn une_tache_sans_fichiers_ne_recoit_pas_ce_que_les_fichiers_d_une_autre_couvrent() {
    let banc = Banc::neuf("epreuve-sans-fichiers", &[("a.txt", "vieux\n")]);
    let reference = banc.commit("reference", &[("a.txt", "neuf\n"), ("b.txt", "neuf\n")]);
    // `b` n'a pas de `fichiers` : `b.txt`, que rien d'autre ne couvre, est à elle ; `a.txt` est à `a`. Si `b` en a
    // besoin sans le dire, elle rougit : sa main, partie de la base, ne l'aurait pas.
    let jouer = |besoin: &str| {
        let preuve = format!("{besoin}{}", contient("neuf", "b.txt"));
        let taches = [tache("a", "fichiers : a.txt\n"), tache("b", &format!("preuve : {preuve}\n"))];
        let (issue, lignes) = banc.jouer(&plan(&contient(".", "a.txt"), &taches), &[], &reference);
        (issue.unwrap(), lignes)
    };
    let (passe, lignes) = jouer("");
    assert!(passe, "{lignes}");
    let (passe, lignes) = jouer(&format!("{} && ", contient("neuf", "a.txt")));
    assert!(!passe, "{lignes}");
    assert!(lignes.contains("b: red: ") && lignes.contains("\n1 of 2 tasks pass"), "{lignes}");
    effacer(&banc.dir);
}

#[test]
fn un_fichier_de_deux_taches_prend_l_etat_de_chacune() {
    let banc = Banc::neuf("epreuve-commun", &[("a.txt", "vieux\n"), ("commun.txt", "debut\n"), ("ote.txt", "x\n")]);
    banc.commit("a", &[("a.txt", "neuf\n"), ("commun.txt", "debut\nligne-a\n")]);
    // La suite ôte `ote.txt`, que les deux peuvent écrire : la dernière l'ôte.
    let suite = [("b.txt", "neuf\n"), ("commun.txt", "debut\nligne-a\nligne-b\n"), ("ote.txt", "")];
    let reference = banc.commit("la suite", &suite);
    // La preuve du plan refuse `ligne-b` sans `b.txt` : posée dès `a`, elle rougirait.
    let ensemble = if cfg!(windows) {
        "(findstr ligne-b commun.txt >nul && if not exist b.txt exit /b 1) || exit /b 0"
    } else {
        "! grep -q ligne-b commun.txt || [ -f b.txt ]"
    };
    let deux = |id: &str| {
        let preuve = contient(&format!("ligne-{id}"), "commun.txt");
        tache(id, &format!("fichiers : {id}.txt commun.txt ote.txt\npreuve : {preuve}\n"))
    };
    let (issue, lignes) = banc.jouer(&plan(ensemble, &[deux("a"), deux("b")]), &[], &reference);
    assert!(issue.unwrap(), "{lignes}");
    effacer(&banc.dir);
}

#[test]
fn une_reference_mauvaise_est_le_refus_6039_et_rien_ne_se_joue() {
    let banc = Banc::neuf("epreuve-6039", &[("a.txt", "vieux\n"), ("b.txt", "vieux\n"), ("c.txt", "un texte\n")]);
    let refusee = |cles: [&str; 2], reference: &str| {
        let taches = [tache("a", cles[0]), tache("b", cles[1])];
        let (issue, lignes) = banc.jouer(&plan(&contient(".", "a.txt"), &taches), &[], reference);
        let refus = issue.unwrap_err();
        assert_eq!((refus.code.numero(), lignes.as_str()), (6039, ""), "{refus}");
        assert!(!banc.dossier.exists(), "{refus}");
        refus.preuve
    };
    let chacune = ["fichiers : a.txt\n", "fichiers : b.txt\n"];
    let commun = ["fichiers : a.txt commun.txt\n", "fichiers : b.txt commun.txt\n"];
    // Rien que git connaisse, un drapeau, la base elle-même.
    for reference in ["nimporte", "--git-dir", &banc.base] {
        refusee(chacune, reference);
    }
    // Un fichier qu'aucune tâche ne peut écrire : il est nommé.
    let ailleurs = banc.commit("ailleurs", &[("a.txt", "neuf\n"), ("doc.md", "une ligne\n")]);
    let vu = refusee(chacune, &ailleurs);
    assert!(vu.contains("doc.md") && !vu.contains("a.txt"), "{vu}");
    // Un fichier renommé compte sous ses deux noms : l'ancien, qu'aucune tâche ne peut écrire, est nommé.
    git(&banc.depot, &["checkout", "-q", "--detach", &banc.base]);
    let renomme = banc.commit("renomme", &[("a2.txt", "un texte\n"), ("c.txt", "")]);
    assert!(refusee(["fichiers : a2.txt\n", "fichiers : b.txt\n"], &renomme).contains("c.txt"));
    // Un commit qui ne descend pas de la base.
    git(&banc.depot, &["checkout", "-q", "--orphan", "orpheline"]);
    refusee(chacune, &banc.commit("orpheline", &[("a.txt", "neuf\n")]));
    // Un fichier que deux tâches peuvent écrire : la première n'a pas de commit à son titre, exactement.
    git(&banc.depot, &["checkout", "-q", "--detach", &banc.base]);
    let sans_titre = banc.commit("a: le commun", &[("commun.txt", "ligne-a\n")]);
    assert!(refusee(commun, &sans_titre).contains("commun.txt"));
    // Les deux commits y sont, dans l'ordre inverse de celui où les tâches se jouent : l'état de `a` porte déjà `b`.
    git(&banc.depot, &["checkout", "-q", "--detach", &banc.base]);
    banc.commit("b", &[("commun.txt", "ligne-b\n")]);
    let inverse = banc.commit("a", &[("commun.txt", "ligne-b\nligne-a\n")]);
    assert!(refusee(commun, &inverse).contains("commun.txt"));
    // Rien ne borne les deux : même avec un commit à chaque titre, `b` recevrait le travail de `a`, que sa main, partie
    // de la base, n'aurait pas.
    git(&banc.depot, &["checkout", "-q", "--detach", &banc.base]);
    banc.commit("a", &[("a.txt", "neuf\n")]);
    let chacune_le_sien = banc.commit("b", &[("b.txt", "neuf\n")]);
    let vu = refusee(["", ""], &chacune_le_sien);
    assert!(vu.contains("a.txt") && vu.contains("`fichiers`"), "{vu}");
    effacer(&banc.dir);
}

#[test]
fn les_refus_de_launch_viennent_avant_toute_preuve() {
    // La base garde un dossier où le plan pose un fichier (6036), ou une leçon mal formée (6031).
    let lecon = ".agents/skills/fausse/SKILL.md";
    for (nom, dans_la_base, attendu) in [("6036", "t.txt/x", 6036), ("6031", lecon, 6031)] {
        let banc = Banc::neuf(&format!("epreuve-{nom}"), &[("a.txt", "vieux\n"), (dans_la_base, "x\n")]);
        let reference = banc.commit("reference", &[("a.txt", "neuf\n")]);
        let (cles, poses): (String, &[_]) = match attendu {
            6036 => (format!("fichiers : a.txt t.txt\n{}", place("t.txt", "gel\n")), &[("a", "t.txt", "gel\n")]),
            _ => ("fichiers : a.txt\n".into(), &[]),
        };
        let (issue, lignes) = banc.jouer(&plan(&contient(".", "a.txt"), &[tache("a", &cles)]), poses, &reference);
        assert_eq!((issue.unwrap_err().code.numero(), lignes.as_str()), (attendu, ""));
        assert!(!banc.dossier.exists());
        effacer(&banc.dir);
    }
    // Un effort que le profil ne permet pas (6033).
    let banc = Banc::neuf("epreuve-6033", &[("a.txt", "vieux\n")]);
    let reference = banc.commit("reference", &[("a.txt", "neuf\n")]);
    let texte = avec_mur_demande("sorte = claude\nefforts_permis = low\n");
    let profil = profil::lire("essai", &texte, None, None).unwrap();
    let plan = plan(&contient(".", "a.txt"), &[tache("a", "fichiers : a.txt\neffort : max\n")]);
    let (issue, lignes) = banc.jouer_sous(&profil, &plan, &[], &reference);
    assert_eq!((issue.unwrap_err().code.numero(), lignes.as_str()), (6033, ""));
    assert!(!banc.dossier.exists());
    effacer(&banc.dir);
}

#[test]
fn une_base_rouge_est_le_refus_6022() {
    let banc = Banc::neuf("epreuve-6022", &[("a.txt", "vieux\n")]);
    let reference = banc.commit("reference", &[("a.txt", "neuf\n")]);
    let plan = plan(&contient("neuf", "a.txt"), &[tache("a", "fichiers : a.txt\n")]);
    let (issue, lignes) = banc.jouer(&plan, &[], &reference);
    assert_eq!(issue.unwrap_err().code.numero(), 6022, "{lignes}");
    effacer(&banc.dir);
}

#[test]
fn les_fichiers_du_plan_se_posent_et_seuls_ceux_que_la_reference_change_les_suivent() {
    // `a` ne tient que par `d/pose.txt`, que le plan pose et que la référence ne porte pas ; `b`, qui peut écrire tout
    // `d/`, le reçoit de la tête, et l'épreuve ne le lui ôte pas.
    let banc = Banc::neuf("epreuve-pose", &[("a.txt", "vieux\n")]);
    let reference = banc.commit("reference", &[("a.txt", "neuf\n"), ("d/b.txt", "neuf\n")]);
    let (pose, preuve) = ("un gel\n", contient("gel", "d/pose.txt"));
    let plan = plan(
        &contient(".", "a.txt"),
        &[
            tache("a", &format!("fichiers : a.txt d/pose.txt\npreuve : {preuve}\n{}", place("d/pose.txt", pose))),
            tache("b", &format!("depend : a\nfichiers : d/\npreuve : {preuve} && {}\n", contient("neuf", "d/b.txt"))),
        ],
    );
    let (issue, lignes) = banc.jouer(&plan, &[("a", "d/pose.txt", pose)], &reference);
    assert!(issue.unwrap(), "{lignes}");
    effacer(&banc.dir);
}

/// Le rouge d'une tâche que la référence ne change pas.
const RIEN_VU: &str = "the hand changed nothing that git sees (a file that git ignores does not count)";

#[test]
fn une_tache_que_la_reference_ne_change_pas_rougit() {
    let banc = Banc::neuf("epreuve-rien", &[("a.txt", "vieux\n")]);
    let reference = banc.commit("reference", &[("a.txt", "neuf\n")]);
    let taches = [tache("a", "fichiers : a.txt\n"), tache("b", "fichiers : b.txt\n")];
    let (issue, lignes) = banc.jouer(&plan(&contient(".", "a.txt"), &taches), &[], &reference);
    assert!(!issue.unwrap(), "{lignes}");
    assert!(lignes.contains(&format!("b: red: {RIEN_VU}\n")), "{lignes}");
    assert!(lignes.contains("a: merged, the plan's proof is green"), "{lignes}");
    effacer(&banc.dir);
    // Une mise en forme qui écrirait `forme.txt` ne fait pas passer `b` : elle ne se joue pas sans changement, et son
    // fichier ne vaut pas le travail de la référence. `a`, que la référence change, la joue : le fichier est permis.
    // `b` est sans `fichiers` : deux tâches qui partagent `forme.txt` s'enchaîneraient, et `b` partirait de la tête, où
    // le fichier de `a` est déjà suivi.
    let banc = Banc::neuf("epreuve-rien-forme", &[("a.txt", "vieux\n")]);
    let reference = banc.commit("reference", &[("a.txt", "neuf\n")]);
    let taches = [tache("a", "fichiers : a.txt forme.txt\n"), tache("b", "")];
    let preuve = format!("{}\nforme : echo x> forme.txt", contient(".", "a.txt"));
    let (issue, lignes) = banc.jouer(&plan(&preuve, &taches), &[], &reference);
    assert!(!issue.unwrap(), "{lignes}");
    assert!(lignes.contains(&format!("b: red: {RIEN_VU}\n")), "{lignes}");
    assert!(lignes.contains("a: merged, the plan's proof is green"), "{lignes}");
    effacer(&banc.dir);
    // Une mise en forme qui défait tout ce que la référence a posé : sur ce qui reste dans le bac, git ne voit rien.
    let banc = Banc::neuf("epreuve-rien-defait", &[("a.txt", "vieux\n")]);
    let reference = banc.commit("reference", &[("a.txt", "neuf\n")]);
    let preuve = format!("{}\nforme : git checkout -q -- .", contient(".", "a.txt"));
    let (issue, lignes) = banc.jouer(&plan(&preuve, &[tache("a", "fichiers : a.txt\n")]), &[], &reference);
    assert!(!issue.unwrap(), "{lignes}");
    assert!(lignes.contains(&format!("a: red: {RIEN_VU}\n")), "{lignes}");
    effacer(&banc.dir);
    // Un fichier épinglé que git ignore : la référence le commite de force, le bac le reçoit, git ne voit rien. Le
    // rouge dit la cause, l'épingle, avant le rien vu.
    let banc = Banc::neuf("epreuve-rien-epingle", &[("a.txt", "vieux\n"), (".gitignore", "/x.txt\n")]);
    let reference = banc.commit("reference", &[("a.txt", "neuf\n"), ("x.txt", "epingle\n")]);
    let epingle = format!("sha256 : x.txt : {}\n", hex(&sha256(b"epingle\n")));
    let taches = [tache("a", "fichiers : a.txt\n"), tache("b", &format!("fichiers : x.txt\n{epingle}"))];
    let (issue, lignes) = banc.jouer(&plan(&contient(".", "a.txt"), &taches), &[], &reference);
    assert!(!issue.unwrap(), "{lignes}");
    let rouge = lignes.lines().find(|ligne| ligne.starts_with("b: red: ")).unwrap_or_default();
    assert!(rouge.contains("x.txt") && rouge.contains("is not added by git"), "{lignes}");
    assert!(!lignes.contains("changed nothing"), "{lignes}");
    effacer(&banc.dir);
}

#[test]
fn un_fichier_que_git_ignore_n_arrive_pas_sur_la_branche_et_l_epreuve_le_dit() {
    let banc = Banc::neuf("epreuve-ignore", &[("a.txt", "vieux\n"), (".gitignore", "/perdu.bin\n")]);
    let reference = banc.commit("reference", &[("a.txt", "neuf\n"), ("perdu.bin", "x\n")]);
    let plan = plan(&contient(".", "a.txt"), &[tache("a", "fichiers : a.txt perdu.bin\n")]);
    let (issue, lignes) = banc.jouer(&plan, &[], &reference);
    assert!(!issue.unwrap(), "{lignes}");
    let fin =
        "\n1 of 1 tasks pass; the branch does not end on the reference: perdu.bin; already green before the task: a\n";
    assert!(lignes.ends_with(fin), "{lignes}");
    effacer(&banc.dir);
}

/// Le même plan mené par la vague, dont la main copie le travail de la référence, puis par l'épreuve : le même verdict,
/// dit du même texte. C'est l'essai qui rougit si l'épreuve s'écarte un jour de la vague.
#[test]
fn l_epreuve_dit_ce_que_la_vague_dirait() {
    let absent = "exact : a.txt : absent\n";
    let autre = format!("sha256 : a.txt : {}\n", hex(&sha256(b"autre\n")));
    let hors = if cfg!(windows) { "forme : echo x> dehors.txt\n" } else { "forme : echo x > dehors.txt\n" };
    for (nom, cle, en_tete, commune, attendu) in [
        ("verte", "", "", ".", None),
        // Une mise en forme ratée n'arrête rien : la preuve juge.
        ("forme", "", "forme : exit 3\n", ".", None),
        ("exact", absent, "", ".", Some("the text that the plan requires is missing from a.txt")),
        ("sha256", autre.as_str(), "", ".", Some("the file a.txt, that the plan pins by sha256")),
        ("rouge", "red : a.txt\n", "", ".", Some("red first: the proof passes on the base plus only a.txt")),
        ("7008", "", "", "vieux", Some("refusée (7008)")),
        ("7013", "", hors, ".", Some("7013 vague.hors_fichiers")),
    ] {
        let banc = Banc::neuf(&format!("epreuve-parite-{nom}"), &[("a.txt", "vieux\n")]);
        let reference = banc.commit("reference", &[("a.txt", "neuf\n")]);
        let cles = format!("fichiers : a.txt\npreuve : {}\n{cle}", contient("neuf", "a.txt"));
        let preuve = format!("{}\n{en_tete}", contient(commune, "a.txt"));
        let plan = plan(preuve.trim_end(), &[tache("a", &cles)]);
        let (issue, lignes) = banc.jouer(&plan, &[], &reference);
        let menees = mener(&banc, &plan, &["a.txt"; 2]);
        assert_eq!(issue.unwrap(), attendu.is_none(), "{nom} : {lignes}");
        assert_eq!(menees[0].is_ok(), attendu.is_none(), "{nom} : {menees:?}");
        if let (Some(attendu), Err(dite)) = (attendu, &menees[0]) {
            assert!(dite.contains(attendu), "{nom}, la vague : {dite}");
            assert!(lignes.contains(attendu), "{nom}, l'épreuve : {lignes}");
        }
        effacer(&banc.dir);
    }
}

/// Deux tâches liées, par la vague puis par l'épreuve : les mêmes sont prises. Quand `a` tombe, `b` ne part pas.
#[test]
fn l_epreuve_prend_les_taches_que_la_vague_prendrait() {
    for (nom, cle, mains, prises) in [
        ("liees", "", ["a.txt", "b.txt"], [true, true]),
        // `a` tombe, à sa relance aussi.
        ("tombee", "exact : a.txt : absent\n", ["a.txt", "a.txt"], [false, false]),
    ] {
        let banc = Banc::neuf(&format!("epreuve-{nom}"), &[("a.txt", "vieux\n")]);
        let reference = banc.commit("reference", &[("a.txt", "neuf\n"), ("b.txt", "neuf\n")]);
        let preuve_de_b = format!("{} && {}", contient("neuf", "a.txt"), contient("neuf", "b.txt"));
        let plan = plan(
            &contient(".", "a.txt"),
            &[
                tache("a", &format!("fichiers : a.txt\n{cle}")),
                tache("b", &format!("depend : a\nfichiers : b.txt\npreuve : {preuve_de_b}\n")),
            ],
        );
        let (_, lignes) = banc.jouer(&plan, &[], &reference);
        let menees = mener(&banc, &plan, &mains);
        assert_eq!([menees[0].is_ok(), menees[1].is_ok()], prises, "{nom}, la vague : {menees:?}");
        assert_eq!(["a", "b"].map(|id| lignes.contains(&format!("{id}: merged, "))), prises, "{nom} : {lignes}");
        effacer(&banc.dir);
    }
}

/// Mène le plan par la vague, sur la base du banc : sa main écrit `neuf` dans le fichier de `mains` au rang de son
/// appel. Rend l'issue de chaque tâche, dans l'ordre du plan.
fn mener(banc: &Banc, plan: &str, mains: &[&str]) -> Vec<Result<(), String>> {
    ecrire(&banc.dir, "travail.txt", "neuf\n");
    let copies: Vec<(&str, &str)> = mains.iter().map(|cible| ("travail.txt", *cible)).collect();
    let profil = Profil::faux(main_qui_copie(&banc.dir, &copies), DELAI);
    let plan = Plan::lire_en(plan.as_bytes(), Mode::Main).unwrap().0;
    let menee = lancer_sur(&banc.depot, &banc.dir.join("vague"), &profil, &plan, DELAI, &banc.base).unwrap();
    menee.issues.into_iter().map(|(_, issue)| issue.map(|_| ())).collect()
}

/// La variable qui nomme le dossier de sortie du faux compilateur : elle n'est qu'à lui.
const CIBLE: &str = "LYDITE_ESSAI_CIBLE";

/// Le faux compilateur que lance la preuve de l'essai suivant, par le binaire des essais. Il « compile » `a.txt` et
/// `b.txt` dans le dossier que nomme `CIBLE`, et juge à la date, comme cargo : une source plus vieille que sa sortie
/// est à jour. Il rougit si les deux sorties sont neuves. Sans la variable, il ne lit ni n'écrit rien.
#[test]
#[ignore = "un outil de l'essai suivant, qui ne se joue pas seul"]
fn faux_compilateur() {
    let Some(cible) = std::env::var_os(CIBLE).map(PathBuf::from) else { return };
    fs::create_dir_all(&cible).unwrap();
    let date = |chemin: &Path| fs::metadata(chemin).and_then(|vu| vu.modified()).ok();
    let compile = |nom: &str| {
        let sortie = cible.join(nom);
        if date(&sortie).is_none_or(|sortie| date(Path::new(nom)).unwrap() > sortie) {
            fs::write(&sortie, fs::read(nom).unwrap()).unwrap();
        }
        fs::read_to_string(&sortie).unwrap().contains("neuf")
    };
    assert!(!(compile("a.txt") & compile("b.txt")), "les deux sont neufs");
}

/// L'erreur du 17/12 : deux tâches vertes seules et rouges ensemble. Chaque bac compile chez lui : la seconde rougit.
/// Sous un dossier commun aux bacs, la dernière preuve reprend le `a` d'un autre arbre, et verdit à tort : c'est
/// pourquoi aucune preuve ne reçoit les variables de cargo qui en imposent un (`tests/epreuve.rs`).
#[test]
fn deux_bacs_ne_partagent_pas_leur_dossier_de_compilation() {
    let banc = Banc::neuf("epreuve-1712", &[("a.txt", "vieux\n"), ("b.txt", "vieux\n"), (".gitignore", "/cible\n")]);
    let reference = banc.commit("reference", &[("a.txt", "neuf\n"), ("b.txt", "neuf\n")]);
    let outil = std::env::current_exe().unwrap();
    let jouer = |cible: &str| {
        let pose = if cfg!(windows) { format!("set {CIBLE}={cible}&&") } else { format!("{CIBLE}='{cible}'") };
        let faux = "conduite::lancer::epreuve::tests::faux_compilateur";
        let preuve = format!("{pose} \"{}\" --ignored --exact {faux}", outil.display());
        let taches = [tache("a", "fichiers : a.txt\n"), tache("b", "fichiers : b.txt\n")];
        let (issue, lignes) = banc.jouer(&plan(&preuve, &taches), &[], &reference);
        (issue.unwrap(), lignes)
    };
    let (passe, lignes) = jouer("cible");
    assert!(!passe, "{lignes}");
    assert!(lignes.contains("a: merged, ") && lignes.contains("b: red: refusée (7008"), "{lignes}");
    let (passe, lignes) = jouer(&banc.dir.join("commun").display().to_string());
    assert!(passe, "le piège ne mord plus : retirer ces variables a-t-il encore une raison ?\n{lignes}");
    effacer(&banc.dir);
}

#[test]
fn lire_la_reference_ne_lance_aucun_programme_du_depot() {
    let banc = Banc::neuf("epreuve-gpg", &[("a.txt", "vieux\n")]);
    // Un faux gpg, que le dépôt nomme et que son `log.showSignature` ferait lancer : il signe de rien, et note chaque
    // appel.
    let (temoin, gpg) = (banc.dir.join("temoin"), banc.dir.join("gpg"));
    let corps = format!(
        "while read -r _; do :; done\necho \"$*\" >> '{}'\ncase \"$*\" in\n\
         *--verify*) echo '[GNUPG:] GOODSIG 0 faux';;\n\
         *) echo '[GNUPG:] SIG_CREATED ' >&2; echo '-----BEGIN PGP SIGNATURE-----'; echo; echo 'ZmF1eA=='; \
         echo '-----END PGP SIGNATURE-----';;\nesac",
        pour_sh(&temoin)
    );
    script(&gpg, &corps);
    #[cfg(unix)]
    crate::essais::chauffer(&gpg);
    git(&banc.depot, &["config", "gpg.format", "openpgp"]);
    git(&banc.depot, &["config", "gpg.program", &pour_sh(&gpg)]);
    git(&banc.depot, &["config", "log.showSignature", "true"]);
    ecrire(&banc.depot, "a.txt", "neuf\n");
    git(&banc.depot, &["commit", "-q", "-a", "-S", "-m", "reference"]);
    // Le témoin marche : un `git log` ordinaire vérifie la signature.
    git(&banc.depot, &["log", "-1", "--format=%s"]);
    assert!(fs::read_to_string(&temoin).unwrap().contains("--verify"), "gpg joue d'ordinaire");
    fs::remove_file(&temoin).unwrap();
    let plan = plan(&contient(".", "a.txt"), &[tache("a", "fichiers : a.txt\n")]);
    let (issue, lignes) = banc.jouer(&plan, &[], "HEAD");
    assert!(issue.unwrap(), "{lignes}");
    assert!(!temoin.exists(), "l'épreuve a lancé le gpg du dépôt : {}", fs::read_to_string(&temoin).unwrap());
    effacer(&banc.dir);
}
