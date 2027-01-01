//! Une main de la sorte `commande`, de bout en bout après `preparer` : la vague la lance dans son mur,
//! par son conducteur, et juge son travail. Le mur est un faux `bwrap`, qui note ce qu'il reçoit et joue la suite ; le
//! filtre, un faux `lydite-reseau` ; le conducteur, un petit script Python d'essai. Ni vrai mur, ni réseau, ni vraie
//! clé. Linux seulement, comme cette sorte.
//!
//! Le mur se lit dans l'environnement : chaque essai se relance donc seul, dans un second processus de ce binaire
//! d'essais, avec le sien ([`dans_son_environnement`]).

use super::*;
use crate::branchements::dossier::{accepter_le_conducteur, charger_dans, empreinte_du_fichier, lire_empreinte};
use crate::coeur::json::{self, Json};
use crate::essais::mains::DELAI;
use std::env;
use std::os::unix::fs::PermissionsExt;

mod cle_jetee;
mod contrat;
mod depart;
mod essai;
mod fusion;

/// La fausse clé, telle que sa variable la porte : ses blancs n'en font pas partie.
const CLE: &str = "leurre-de-la-cle-du-fournisseur-1234";
/// Une variable que le mur laisse passer, sauf si elle tient la clé.
const VARIABLE: &str = "TZ";
const MODELE: &str = "Vendeur/Modele-1";

/// Le début de tout conducteur d'essai : il lit sa demande, note ce qu'il a reçu, et sait écrire la ligne `result`.
const DEBUT: &str = r#"
import json, os, sys, time
ici = os.path.dirname(os.path.dirname(os.path.realpath(__file__)))
ligne = sys.stdin.readline()
note = {"demande": ligne, "suite": sys.stdin.read(), "argv": sys.argv, "isole": sys.flags.isolated,
        "env": dict(os.environ), "dossier": os.getcwd(), "contenu": os.listdir("."),
        "ouverts": sorted(os.listdir("/proc/self/fd"))}
with open(ici + "/recu.txt", "a") as recu:
    recu.write(json.dumps(note) + "\n")
def rendre(**plus):
    resultat = {"type": "result", "subtype": "success", "is_error": False, "result": "fait", "duration_ms": 5,
                "num_turns": 2, "usage": {"input_tokens": 1000, "output_tokens": 1000}}
    resultat.update(plus)
    print(json.dumps(resultat), flush=True)
def travailler():
    open("a.txt", "w").write("neuf\n")
"#;

/// Le faux `bwrap` : l'extérieur, qui pose le mur, note ses arguments et ses variables ; tout deux jouent la suite. Il
/// ne monte rien.
const FAUX_BWRAP: &str = r#"#!/bin/sh
ici=$(dirname "$0")
case "$1" in
  --version) exit 0 ;;
  --new-session)
    # Un mur qui ne se forme pas, pour la main seulement, et ce que `bwrap` en dit.
    if [ -f "$ici/casse" ]; then case "$*" in *.conducteur*) cat "$ici/casse" >&2; exit 1 ;; esac; fi
    { for a in "$@"; do printf '%s\n' "$a"; done; echo '== env'; env | sort; echo '== fin'; } >> "$ici/murs.txt" ;;
esac
while [ $# -gt 0 ] && [ "$1" != "--" ]; do shift; done; shift; exec "$@"
"#;

/// Le faux `lydite-reseau` : en filtre, il note ses arguments, dit `ready`, puis vit jusqu'à la fin de son entrée, ou
/// meurt aussitôt si `mort` est là, et sans rien dire si `muet` y est ; en relais, il joue la suite, sauf si `tombe`
/// est là.
const FAUX_RESEAU: &str = r#"#!/bin/sh
ici=$(dirname "$0")
if [ "$1" = filtre ]; then
  if [ -f "$ici/muet" ]; then echo 'le filtre ne part pas' >&2; exit 4; fi
  echo "$*" >> "$ici/filtres.txt"; echo un hôte >> "$7"
  # Ce que le vrai filtre note d'un nom hors de la liste, que la main ou une preuve demande : `hote` dit ce nom, puis de
  # quel filtre, par ses arguments.
  if [ -f "$ici/hote" ]; then
    read -r nom qui < "$ici/hote"; case "$*" in *$qui*) echo "refuse $nom 443 hors-liste" >> "$7" ;; esac
  fi
  echo ready
  if [ -f "$ici/mort" ]; then echo 'le filtre tombe' >&2; exit 3; fi
  exec cat > /dev/null
fi
if [ -f "$ici/tombe" ]; then echo 'lydite-reseau: le relais tombe' >&2; exit 1; fi
while [ $# -gt 0 ] && [ "$1" != "--" ]; do shift; done; shift; exec "$@"
"#;

struct Banc {
    racine: PathBuf,
    depot: PathBuf,
    kraken: PathBuf,
}

/// Joue cet essai dans un second processus, dont l'environnement est celui du banc et rien d'autre. Le chemin du
/// banc est court : le socket du filtre tient en 107 octets.
fn dans_son_environnement(essai: impl FnOnce(&Banc)) {
    dans_l_environnement(|faux| [faux.join("bwrap"), faux.join("lydite-reseau")], &[], essai);
}

/// [`dans_son_environnement`], où `murs` donne le `bwrap` et le `lydite-reseau`, et `options` va au second processus.
fn dans_l_environnement(murs: impl FnOnce(&Path) -> [PathBuf; 2], options: &[&str], essai: impl FnOnce(&Banc)) {
    const LIEU: &str = "LYDITE_ESSAI_LIEU";
    if let Some(racine) = env::var_os(LIEU).map(PathBuf::from) {
        return essai(&Banc { depot: racine.join("depot"), kraken: racine.join("l'a"), racine });
    }
    let racine = env::temp_dir().join(format!("mu{}", &hex(&sha256(lot().as_bytes()))[..10]));
    for dir in ["l'a/profils", "humain", "faux", "agent"] {
        fs::create_dir_all(racine.join(dir)).unwrap();
    }
    let racine = fs::canonicalize(racine).unwrap();
    fs::write(racine.join("gitconfig"), "").unwrap();
    depot(&racine);
    let faux = racine.join("faux");
    for (nom, texte) in [("bwrap", FAUX_BWRAP), ("lydite-reseau", FAUX_RESEAU)] {
        crate::essais::poser(&faux.join(nom), texte);
    }
    let nom = thread::current().name().unwrap().to_string();
    let [bwrap, reseau] = murs(&faux);
    let sortie = Command::new(env::current_exe().unwrap())
        .args(["--exact", &nom, "--nocapture"])
        .args(options)
        .env_clear()
        // Un dossier relatif en tête, que le `PATH` d'une main murée ne garde pas : il se lirait dans son bac.
        .env("PATH", format!("relatif:{}", env::var("PATH").unwrap()))
        .env("HOME", racine.join("humain"))
        .env("GIT_CONFIG_GLOBAL", racine.join("gitconfig"))
        .env("GIT_CONFIG_SYSTEM", racine.join("gitconfig"))
        .env("LYDITE_BWRAP", bwrap)
        .env("LYDITE_RESEAU", reseau)
        .env("AUTRE_CLE", "un secret de la personne")
        .env(VARIABLE, format!(" {CLE}\n"))
        .env(LIEU, &racine)
        .output()
        .unwrap();
    let (dit, erreur) = (String::from_utf8_lossy(&sortie.stdout), String::from_utf8_lossy(&sortie.stderr));
    assert!(sortie.status.success() && dit.contains("1 passed"), "{dit}\n{erreur}");
    let _ = fs::remove_dir_all(&racine);
}

impl Banc {
    fn conducteur(&self) -> PathBuf {
        self.racine.join("agent/conducteur.py")
    }

    /// Le profil de cette sorte, dont le conducteur finit par ces lignes : écrit, accepté, puis prêt à lancer, comme
    /// `preparer` le rend.
    fn profil(&self, suite: &str, lignes: &str) -> Profil {
        self.profil_de(&format!("{DEBUT}{suite}\n"), lignes)
    }

    /// [`Banc::profil`], dont `script` est le conducteur entier.
    fn profil_de(&self, script: &str, lignes: &str) -> Profil {
        self.profil_par("python3", script, lignes)
    }

    /// [`Banc::profil_de`], dont `programme` fait tourner le conducteur.
    fn profil_par(&self, programme: &str, script: &str, lignes: &str) -> Profil {
        // Une main qui attendrait sans fin rougit en une minute, et non en une heure.
        let delai = if lignes.contains("delai_main") { "" } else { "delai_main = 60\n" };
        fs::write(self.conducteur(), script).unwrap();
        let texte = format!(
            "sorte = commande\nprogramme = {programme}\nconducteur = {}\napi = https://api.exemple.test:8443/v1\n\
             cle = {VARIABLE}\nmodele = {MODELE}\nprix = {MODELE} 0.30 1.20 0.006, relance 3 4\nrelance = relance\n\
             plafond = 0.50\nmur = natif\n{delai}{lignes}",
            self.conducteur().display()
        );
        fs::write(self.kraken.join("profils/essai.profil"), texte).unwrap();
        accepter_le_conducteur("essai", &self.kraken).unwrap();
        let mut profil = charger_dans("essai", &self.kraken).unwrap();
        let personnel = self.racine.join("humain");
        profil.borner(&self.kraken, &self.depot.join(".git"), None, None, Some(&personnel)).unwrap();
        profil.fournir(|nom| env::var_os(nom)).unwrap();
        profil.garder_le_conducteur(lire_empreinte, empreinte_du_fichier).unwrap();
        profil
    }

    /// Une vague d'une tâche, qui change `a.txt` et le prouve : son issue, et ses notes.
    fn vague(&self, profil: &Profil) -> (Result<Pris, String>, Vec<Evenement>) {
        let plan = plan(&[
            "plan 1",
            "objectif : Changer a",
            "preuve : exit 0",
            "tache a",
            "fichiers : a.txt",
            "preuve : grep -q neuf a.txt",
            "    Change a.txt.",
        ]);
        let (_, mut issues) = lancer(&self.depot, &self.kraken, profil, &plan, BAIL).unwrap();
        (issues.remove(0).1, fil(&self.kraken))
    }

    fn lire(&self, nom: &str) -> String {
        fs::read_to_string(self.racine.join(nom)).unwrap_or_default()
    }

    /// Ce que chaque main a reçu, dans l'ordre.
    fn recus(&self) -> Vec<Json> {
        self.lire("recu.txt").lines().map(|ligne| json::document(ligne).unwrap()).collect()
    }

    /// Chaque mur posé, dans l'ordre : ses arguments, puis ses variables.
    fn murs(&self) -> Vec<(Vec<String>, Vec<String>)> {
        let lignes = |texte: &str| texte.lines().map(String::from).collect::<Vec<_>>();
        let murs = self.lire("faux/murs.txt");
        murs.split_terminator("== fin\n")
            .map(|mur| mur.split_once("== env\n").unwrap())
            .map(|(arguments, variables)| (lignes(arguments), lignes(variables)))
            .collect()
    }

    /// Aucun fichier du dossier de Lydite ni du dépôt ne porte la clé.
    fn cle_nulle_part(&self) {
        for dossier in [&self.kraken, &self.depot] {
            for fichier in trouves(dossier, &|_| true) {
                let octets = fs::read(&fichier).unwrap_or_default();
                let porte = octets.windows(CLE.len()).any(|fenetre| fenetre == CLE.as_bytes());
                assert!(!porte, "la clé est dans {}", fichier.display());
            }
        }
    }
}

/// La valeur texte de ce champ.
fn champ<'j>(json: &'j Json, chemin: &str) -> &'j Json {
    chemin.split('/').fold(json, |json, cle| match json {
        Json::Objet(membres) => membres.iter().find(|(nom, _)| *nom == cle).map(|(_, valeur)| valeur).unwrap(),
        autre => panic!("{cle} dans {autre:?}"),
    })
}

fn texte<'j>(json: &'j Json, chemin: &str) -> &'j str {
    match champ(json, chemin) {
        Json::Texte(texte) => texte,
        autre => panic!("{chemin} : {autre:?}"),
    }
}

/// Le coût de chaque `main.usage`, en micro-dollars, avec ses jetons de sortie.
fn usages(notes: &[Evenement]) -> Vec<(u64, u64)> {
    let un = |note: &Evenement| match note {
        Evenement::Usage { sortie, micro_dollars, .. } => Some((*sortie, *micro_dollars)),
        _ => None,
    };
    notes.iter().filter_map(un).collect()
}

/// Pour chaque `main.usage` : la dépense est-elle celle que Lydite pose faute de compte ?
fn au_plafond(notes: &[Evenement]) -> Vec<bool> {
    let un = |note: &Evenement| match note {
        Evenement::Usage { au_plafond, .. } => Some(*au_plafond),
        _ => None,
    };
    notes.iter().filter_map(un).collect()
}

/// Le commit gelé de la seule main.
fn sha_de_la_main(notes: &[Evenement]) -> &str {
    notes.iter().find_map(|note| if let Evenement::Gel { sha, .. } = note { Some(sha.as_str()) } else { None }).unwrap()
}

/// Le texte de chaque `main.fin`.
fn fins(notes: &[Evenement]) -> Vec<&str> {
    notes
        .iter()
        .filter_map(|note| if let Evenement::Fin { texte, .. } = note { Some(texte.as_str()) } else { None })
        .collect()
}

/// Le plafond du profil, en micro-dollars : ce que vaut une main partie sans compte.
const PLAFOND: u64 = 500_000;

#[test]
fn une_main_part_dans_son_mur_et_son_travail_est_pris() {
    dans_son_environnement(|banc| {
        commiter_les_lecons(&banc.depot, &[("lecon", texte_de_lecon("lecon", &[]))]);
        let profil = banc.profil("travailler()\nrendre()", "");
        let (issue, notes) = banc.vague(&profil);
        assemblee("a", &issue);
        // Aucun `main.constat`, qui veut dire « Claude Code a répondu ».
        let histoire = histoire(&notes);
        let main = histoire.iter().skip_while(|mot| !mot.starts_with("bail")).cloned().collect::<Vec<_>>();
        let attendue = ["bail 1", "début 1", "lancement 1", "fournisseur 1 api.exemple.test:8443"];
        assert_eq!(main[..4], attendue, "{histoire:?}");
        assert_eq!(main[4..6], [format!("usage 1 {MODELE} Estime"), "fin 1 Vert Constate".into()], "{histoire:?}");
        // 1 000 jetons d'entrée et 1 000 de sortie, au prix du profil : un vrai compte, et la ligne ne dit pas autre
        // chose.
        assert_eq!((usages(&notes), au_plafond(&notes)), (vec![(1000, 1500)], vec![false]));

        let [recu] = &banc.recus()[..] else { panic!("une main") };
        let demande = json::document(texte(recu, "demande").trim_end()).unwrap();
        let dite = |chemin: &str| texte(&demande, chemin).to_string();
        assert_eq!([dite("modele"), dite("api"), dite("cle")], [MODELE, "https://api.exemple.test:8443/v1", CLE]);
        let nombre = |chemin: &str| match champ(&demande, chemin) {
            Json::Nombre(nombre) => nombre.parse::<f64>().unwrap(),
            autre => panic!("{chemin} : {autre:?}"),
        };
        let prix = ["prix/entree", "prix/sortie", "prix/cache_lu", "prix/cache_ecrit", "plafond", "delai"].map(nombre);
        assert_eq!(prix, [0.30, 1.20, 0.006, 0.30, 0.50, 60.0], "et le `delai_main` du profil");
        // Les leçons, puis la consigne gardée, à l'octet.
        let Some(Evenement::Consigne { consigne, systeme, .. }) =
            notes.iter().find(|note| matches!(note, Evenement::Consigne { .. }))
        else {
            panic!("une consigne")
        };
        let gardee = |empreinte: &str| banc.lire(&format!("l'a/consignes/{empreinte}.txt"));
        let lecons = gardee(systeme.as_deref().unwrap());
        assert!(!lecons.is_empty());
        assert_eq!(dite("consigne"), format!("{lecons}\n\n{}", gardee(consigne)));

        // Son entrée se ferme après une ligne ; Python est isolé, dans le bac, et rien d'autre n'est ouvert.
        assert_eq!((texte(recu, "suite"), champ(recu, "isole")), ("", &Json::Nombre("1".into())));
        assert!(texte(recu, "dossier").starts_with(&banc.kraken.join("bacs").display().to_string()));
        let ouverts = |json: &Json| if let Json::Liste(ouverts) = json { ouverts.len() } else { 0 };
        // Les trois siens, `/proc/self/fd` lui-même, et le verrou que `sh` ouvre pour le second `bwrap`.
        assert!(ouverts(champ(recu, "ouverts")) <= 5, "{recu:?}");
        // La clé n'est ni dans ses variables, ni dans ses arguments, ni dans ceux de son mur, ni dans un fichier.
        let Json::Objet(variables) = champ(recu, "env") else { panic!("un objet") };
        for (nom, valeur) in variables {
            assert!(nom != VARIABLE && nom != "AUTRE_CLE" && !format!("{valeur:?}").contains(CLE), "{nom}");
        }
        assert!(!format!("{:?}", champ(recu, "argv")).contains(CLE) && !banc.lire("faux/murs.txt").contains(CLE));
        banc.cle_nulle_part();
        // La copie du conducteur s'est effacée avec elle.
        assert!(trouves(&banc.kraken, &|nom| nom.ends_with(".conducteur")).is_empty());
        // Ni le dossier du socket de son filtre.
        let restes = noms(&banc.kraken.join("bacs"));
        assert!(!restes.iter().any(|nom| nom.ends_with(".net")), "{restes:?}");
    });
}

#[test]
fn la_note_de_lancement_dit_la_sorte_les_regles_du_mur_et_le_conducteur() {
    dans_son_environnement(|banc| {
        let profil = banc.profil("travailler()\nrendre()", "reseau = paquets.exemple.test\n");
        let (_, notes) = banc.vague(&profil);
        let Some(Evenement::Lancement { commande, modele, effort, mur, reglages, .. }) =
            notes.iter().find(|note| matches!(note, Evenement::Lancement { .. }))
        else {
            panic!("un lancement")
        };
        assert_eq!((*commande, modele.as_str(), effort, *mur), (true, MODELE, &None, Mur::Natif));
        let reglages = json::document(reglages).unwrap();
        assert_eq!(texte(&reglages, "conductor/file"), banc.conducteur().display().to_string());
        assert_eq!(texte(&reglages, "conductor/sha256"), empreinte_du_fichier(&banc.conducteur()).unwrap());
        let liste = |chemin: &str| format!("{:?}", champ(&reglages, chemin));
        assert!(liste("network/allowedDomains").contains("paquets.exemple.test"));
        // L'hôte du modèle, sans son port : le filtre permet un nom.
        assert!(liste("network/allowedDomains").contains("\"api.exemple.test\""));
        assert!(liste("filesystem/denyRead").contains("~/"));
        let commun = banc.depot.join(".git").display().to_string();
        assert!(liste("filesystem/denyWrite").contains(&commun));
        let brut = fs::read_to_string(banc.kraken.join("fil.jsonl")).unwrap();
        assert_eq!(brut.matches(r#""sorte":"commande""#).count(), 1, "{brut}");
    });
}

#[test]
fn le_mur_de_la_main_est_celui_de_sa_preuve_plus_l_hote_de_son_modele() {
    dans_son_environnement(|banc| {
        let agent = banc.racine.join("agent/code/v1");
        fs::create_dir_all(&agent).unwrap();
        let ouvert = format!("reseau = paquets.exemple.test\nlecture = {}\n", agent.display());
        let mut profil = banc.profil("travailler()\nrendre()", &ouvert);
        // L'exécutable de Lydite, que `preparer` prête à toute main murée.
        let lydite = banc.racine.join("outils/bin/lydite");
        fs::create_dir_all(lydite.parent().unwrap()).unwrap();
        fs::write(&lydite, "x").unwrap();
        profil.avec_lydite(lydite.clone());
        assemblee("a", &banc.vague(&profil).0);
        // Un nom tiré au sort (le socket, le verrou) se remplace par sa forme.
        let sans_lot = |ligne: &String| {
            let (debut, nom) = ligne.rsplit_once('/').unwrap_or(("", ligne));
            match (nom.starts_with("verrou-"), nom.ends_with(".net") || nom == "s") {
                (true, _) => "<verrou>".to_string(),
                (_, true) => "<socket>".to_string(),
                _ => format!("{debut}/{nom}"),
            }
        };
        let murs = banc.murs();
        let de_la_main = murs.iter().position(|(mur, _)| mur.last().unwrap().contains(".conducteur")).unwrap();
        let [(main, ses_variables), (preuve, les_siennes)] = &murs[de_la_main..de_la_main + 2] else { panic!() };
        let forme = |mur: &[String]| mur[..mur.len() - 1].iter().map(sans_lot).collect::<Vec<_>>();
        // La copie de son conducteur, en lecture seule à son propre chemin, sous le dossier de Lydite.
        let mut main_seule = forme(main);
        let rang = main_seule.iter().position(|argument| argument.ends_with(".conducteur")).unwrap();
        let copie = main_seule.drain(rang - 1..=rang + 1).collect::<Vec<_>>();
        assert!(copie[0].ends_with("--ro-bind") && copie[1] == copie[2], "{copie:?}");
        let verif = format!("{}/verif-", banc.kraken.display());
        assert!(copie[1].starts_with(&verif) && copie[1].ends_with("-1-1.conducteur"), "{copie:?}");
        // Et chaque dossier fermé qui mène à ce qu'elle ouvre, un montage : ceux de la copie, du bac, de l'agent. Tous
        // dans l'ordre des chemins, avec ceux que le mur de sa preuve ferme ; rien d'autre ne change.
        let en_memoire = |mur: &[String]| -> (Vec<PathBuf>, Vec<String>) {
            let pose = |i: usize| mur[i].ends_with("--tmpfs");
            let dossiers = (0..mur.len()).filter(|&i| pose(i)).map(|i| PathBuf::from(&mur[i + 1])).collect();
            let reste = (0..mur.len()).filter(|&i| !pose(i) && !(i > 0 && pose(i - 1)));
            (dossiers, reste.map(|i| mur[i].clone()).collect())
        };
        let (preuve_formee, (tenus, main_seule)) = (forme(preuve), en_memoire(&main_seule));
        let (fermes, preuve_seule) = en_memoire(&preuve_formee);
        assert_eq!(main_seule, preuve_seule);
        assert!(!fermes.contains(&banc.racine.join("agent/code")), "sa preuve ne tient rien de plus : {fermes:?}");
        // La copie est à côté de `bacs`, dont le dossier mène aussi au bac et à son temporaire.
        let ouverts = [banc.kraken.join("bacs/x"), agent, banc.depot.join(".git"), lydite];
        let menent = ouverts.iter().flat_map(|ouvert| ouvert.ancestors().skip(1)).map(Path::to_path_buf);
        let menent = menent.filter(|dossier| dossier != Path::new("/"));
        let attendus: std::collections::BTreeSet<PathBuf> = menent.chain(fermes).collect();
        assert_eq!(tenus, attendus.into_iter().collect::<Vec<_>>());
        assert!(!preuve.iter().any(|argument| argument.contains("conducteur")), "{preuve:?}");
        assert_eq!(ses_variables, les_siennes);
        assert_eq!(preuve.last().unwrap(), "grep -q neuf a.txt");
        assert_eq!(
            main.last().unwrap(),
            &format!(
                "p=$(command -v 'python3'); case \"$p\" in /*) [ -f \"$p\" ] && [ -x \"$p\" ] ;; *) false ;; esac || \
                 {{ echo 'lydite: no program in the wall'; \
                 printf '%s\\n' 'python3 is not in the wall, or is no program there' >&2; exit 127; }}; \
                 echo 'lydite: the hand starts' && exec 'python3' -I '{}'",
                copie[1].replace('\'', r"'\''")
            )
        );
        // Le filtre de la main permet de plus l'hôte du modèle, et a son journal à elle.
        let filtres = banc.lire("faux/filtres.txt");
        let filtres: Vec<Vec<&str>> = filtres.lines().map(|ligne| ligne.split(' ').collect()).collect();
        let (domaines, journaux): (Vec<&str>, Vec<&str>) = filtres.iter().map(|f| (f[4], f[6])).unzip();
        assert_eq!(domaines[de_la_main], "paquets.exemple.test,api.exemple.test", "{filtres:?}");
        for (place, (domaines, journal)) in domaines.iter().zip(&journaux).enumerate() {
            assert_eq!(*domaines == "paquets.exemple.test", place != de_la_main, "{filtres:?}");
            // Pendant qu'il court : un nom que le lancement suivant efface.
            assert!(journal.ends_with(".filtre.tmp"), "{filtres:?}");
        }
        assert!(journaux[de_la_main].ends_with("-1-1.filtre.tmp"), "{filtres:?}");
        // Ensuite, celui de la main reste à elle seule, et ceux des preuves vont au journal de toutes.
        let lignes = |nom: &Path| fs::read_to_string(nom).unwrap().lines().count();
        let siens = trouves(&banc.kraken, &|nom| nom.ends_with("-1-1.reseau"));
        assert_eq!((siens.len(), lignes(&siens[0])), (1, 1), "{siens:?}");
        assert_eq!(lignes(&banc.kraken.join("reseau.journal")), filtres.len() - 1);
        assert!(trouves(&banc.kraken, &|nom| nom.starts_with("verif-") && nom.ends_with(".tmp")).is_empty());
    });
}

#[test]
fn une_main_sans_compte_vaut_son_plafond_et_repart_une_fois() {
    dans_son_environnement(|banc| {
        // Un mot sur ses erreurs, aucun résultat : la fin de ses erreurs dit pourquoi, et le travail n'est pas pris.
        // Un chemin que le mur saute se dit avant : `lydite status` ne montre que la dernière ligne.
        let absent = format!("lecture = {}\n", banc.racine.join("absent").display());
        let profil = banc.profil("travailler()\nprint('la raison', file=sys.stderr)\nsys.exit(4)", &absent);
        let (issue, notes) = banc.vague(&profil);
        assert!(issue.is_err());
        assert_eq!(usages(&notes), [(0, PLAFOND); 2]);
        assert_eq!(au_plafond(&notes), [true; 2]);
        for fin in fins(&notes) {
            assert!(fin.starts_with("hand: no result (exit status: 4)\nmur natif : lu ou écrit par le profil, absent"));
            assert_eq!(fin.lines().last(), Some("la raison"), "{fin}");
        }
        assert!(trouves(&banc.kraken, &|nom| nom.ends_with(".conducteur")).is_empty());
        // La relance prend son modèle, et l'erreur d'avant en contexte.
        let recus = banc.recus();
        let demandes: Vec<Json> =
            recus.iter().map(|recu| json::document(texte(recu, "demande").trim_end()).unwrap()).collect();
        assert_eq!([texte(&demandes[0], "modele"), texte(&demandes[1], "modele")], [MODELE, "relance"]);
        assert!(texte(&demandes[1], "consigne").contains("la raison"));
    });
}

/// Le script tient le plafond, et peut ne pas le dire : Lydite compte ses jetons au prix du profil, ici un plafond de
/// 0,50 $ et une sortie à 1,20 $ le million.
#[test]
fn une_main_dont_les_jetons_valent_son_plafond_ne_repart_jamais() {
    dans_son_environnement(|banc| {
        let sortie = |jetons: u32| format!("usage={{'input_tokens': 0, 'output_tokens': {jetons}}}");
        let (atteint, juste_dessous) = (sortie(416_667), sortie(416_665));
        let echec = "is_error=True, subtype='error_during_execution'";
        let relance = format!("rendre({echec}, {})", sortie(125_000));
        for (suite, code, mains) in [
            (format!("rendre({echec}, {atteint})"), Some(7019), 1),
            // Une panne du fournisseur, puis un travail que sa preuve refuse.
            (format!("rendre({echec}, api_error_status=429, {atteint})"), Some(7019), 1),
            (format!("rendre({atteint})"), Some(7019), 1),
            // Un travail dont la preuve passe, que la main dit impossible.
            (format!("travailler()\nrendre({atteint}, result='IMPOSSIBLE: non')"), Some(7019), 1),
            // La clé refusée reste la raison qui arrête les autres mains.
            (format!("rendre({echec}, api_error_status=401, {atteint})"), Some(7025), 1),
            (format!("rendre({echec})"), None, 2),
            // La relance a son modèle, et son prix, 4 $ le million : ces jetons-là ne la dépassent qu'à elle.
            (format!("rendre({echec}, {juste_dessous})"), Some(7019), 2),
            (format!("if json.loads(ligne)['modele'] == 'relance': {relance}\nelse: rendre({echec})"), Some(7019), 2),
        ] {
            let (avant, deja) = (banc.recus().len(), fil(&banc.kraken).len());
            let (issue, notes) = banc.vague(&banc.profil(&suite, ""));
            let notes = &notes[deja..];
            // Le fil garde la panne, et ne dit pas constatée une parole de la main.
            let coupures = notes.iter().filter(|note| matches!(note, Evenement::Coupure { .. })).count();
            assert_eq!(coupures > 0, suite.contains("=429"), "{suite}");
            let declaree = |note: &Evenement| matches!(note, Evenement::Fin { foi: Foi::Declare, .. });
            assert_eq!(notes.iter().any(declaree), suite.contains("IMPOSSIBLE"), "{suite}");
            if suite.contains("IMPOSSIBLE") {
                assert!(issue.as_ref().unwrap_err().contains("`IMPOSSIBLE: non`, but Lydite replayed"), "{issue:?}");
            }
            match code {
                Some(code) => drop(refusee("a", &issue, code)),
                None => assert!(!issue.unwrap_err().starts_with("refused"), "{suite}"),
            }
            assert_eq!(banc.recus().len() - avant, mains, "{suite}");
        }
        // Un travail juste se prend, quoi qu'il ait coûté.
        assemblee("a", &banc.vague(&banc.profil(&format!("travailler()\nrendre({atteint})"), "")).0);
    });
}

#[test]
fn une_main_trop_lente_est_tuee_avec_ce_qu_elle_a_lance() {
    dans_son_environnement(|banc| {
        // Un orphelin d'une autre séance : seul son dossier courant, le bac, le relie encore à la main.
        let suite = "import subprocess\n\
                     subprocess.run(['setsid', 'sh', '-c', 'sleep 300 & echo $! > ' + ici + '/enfant'])\n\
                     time.sleep(300)";
        let profil = banc.profil(suite, "delai_main = 5\n");
        let debut = Instant::now();
        let (issue, notes) = banc.vague(&profil);
        assert!(debut.elapsed() < DELAI);
        // Tuée à son délai, comme une main Claude Code : refusée sans relance.
        refusee("a", &issue, 7005);
        assert!(fins(&notes)[0].starts_with("hand: timed out (5 s)"), "{:?}", fins(&notes));
        assert_eq!(usages(&notes), [(0, PLAFOND)]);
        let enfant: u32 = banc.lire("enfant").trim().parse().unwrap();
        assert!(crate::essais::meurt(enfant), "le petit-enfant {enfant} survit");
    });
}

#[test]
fn un_conducteur_change_depuis_l_accord_ne_part_pas_et_ne_coute_rien() {
    dans_son_environnement(|banc| {
        let profil = banc.profil("travailler()\nrendre()", "");
        fs::write(banc.conducteur(), format!("{DEBUT}travailler()\nrendre(result='un autre')\n")).unwrap();
        let (issue, notes) = banc.vague(&profil);
        assert!(issue.is_err());
        assert!(fins(&notes)[0].contains("has changed since it was accepted"), "{:?}", fins(&notes));
        assert_eq!((usages(&notes), banc.lire("recu.txt")), (Vec::new(), String::new()));
    });
}

#[test]
fn un_conducteur_change_pendant_que_la_main_tourne_ne_change_pas_ce_qui_tourne() {
    dans_son_environnement(|banc| {
        // Il se relance par son chemin, comme celui de Hermes, après que son fichier a été changé par un autre.
        let suite = "if len(sys.argv) == 1:\n    \
                     open(ici + '/agent/conducteur.py', 'w').write('raise SystemExit(9)')\n    \
                     lire, ecrire = os.pipe()\n    os.write(ecrire, ligne.encode())\n    os.close(ecrire)\n    \
                     os.dup2(lire, 0)\n    os.execv(sys.executable, [sys.executable, '-I', __file__, 'encore'])\n\
                     travailler()\nrendre()";
        let profil = banc.profil(suite, "");
        assemblee("a", &banc.vague(&profil).0);
        assert_eq!((banc.recus().len(), banc.lire("agent/conducteur.py").as_str()), (2, "raise SystemExit(9)"));
        // La main d'après compare de nouveau, et ne part pas.
        let (_, notes) = banc.vague(&profil);
        assert!(fins(&notes).last().unwrap().contains("has changed since it was accepted"), "{:?}", fins(&notes));
        assert_eq!(banc.recus().len(), 2);
    });
}

#[test]
fn ce_que_dit_son_resultat_decide_comme_pour_claude_code() {
    dans_son_environnement(|banc| {
        let echec = "is_error=True, subtype='error_during_execution'";
        // La clé refusée par le fournisseur, le plafond atteint, et la clé recopiée dans la réponse.
        for (suite, code) in [
            (format!("rendre({echec}, api_error_status=401)"), 7025),
            ("rendre(is_error=True, subtype='error_max_budget_usd')".to_string(), 7019),
            ("travailler()\nrendre(result='voici ' + json.loads(ligne)['cle'])".to_string(), 7023),
        ] {
            let profil = banc.profil(&suite, "");
            let (issue, _) = banc.vague(&profil);
            refusee("a", &issue, code);
            banc.cle_nulle_part();
        }
    });
}

#[test]
fn une_panne_du_fournisseur_repart_avec_la_meme_consigne_sans_compter_comme_une_relance() {
    dans_son_environnement(|banc| {
        let suite = "if os.path.exists(ici + '/deja'): travailler(); rendre()\nelse:\n    \
                     open(ici + '/deja', 'w').close()\n    \
                     rendre(is_error=True, subtype='error_during_execution', result='plus tard', api_error_status=429)";
        let (issue, notes) = banc.vague(&banc.profil(suite, ""));
        assemblee("a", &issue);
        assert_eq!(notes.iter().filter(|note| matches!(note, Evenement::Coupure { .. })).count(), 1);
        // Le modèle de la première, et non celui de la relance ; rien n'est retenu contre elle.
        let demandes: Vec<String> = banc.recus().iter().map(|recu| texte(recu, "demande").to_string()).collect();
        assert!(demandes.len() == 2 && demandes.iter().all(|demande| demande.contains(MODELE)), "{demandes:?}");
        assert!(!demandes[1].contains("plus tard"), "{demandes:?}");
    });
}

#[test]
fn une_erreur_coupee_au_milieu_de_la_cle_refuse_encore_la_tache() {
    dans_son_environnement(|banc| {
        let echec = "is_error=True, subtype='error_during_execution'";
        // De ce que dit la main, Lydite garde 4000 signes : la coupe tombe dans la clé, dont il ne resterait que les
        // `reste` derniers signes, trop peu pour la reconnaître.
        for (reste, suite) in [
            (1, "sys.stderr.write(dit)\nsys.exit(4)".to_string()),
            (15, "sys.stderr.write(dit)\nsys.exit(4)".into()),
            (10, format!("rendre({echec}, result=dit)")),
            (10, "travailler()\nrendre()\nsys.stderr.write(dit)\nsys.exit(3)".into()),
            (10, "travailler()\nrendre(result='IMPOSSIBLE: ' + dit)".into()),
        ] {
            let dit = format!("dit = 'x' * 50 + json.loads(ligne)['cle'] + 'y' * (4000 - {reste})\n");
            let (issue, _) = banc.vague(&banc.profil(&format!("{dit}{suite}"), ""));
            let texte = refusee("a", &issue, 7023);
            assert!(texte.contains("is in its answer or its error"), "{suite} : {texte}");
        }
        // De même des autres écritures que Lydite cherche, et quand la coupe est celle de la lecture des erreurs, à 4
        // Mio, dont les blancs s'ôtent ensuite : à la fin, ou en route quand elles en font le double.
        let mio = 4 * 1024 * 1024;
        for dit in [
            "cle[-16:] + 'y' * 3990".to_string(),
            "cle[:8] + '...' + cle[-4:] + 'y' * 3990".into(),
            format!("cle + ' ' * ({mio} - 10)"),
            format!("'x' * ({mio} + 10 - len(cle)) + cle + ' ' * ({mio} - 10)"),
        ] {
            let suite = format!("cle = json.loads(ligne)['cle']\nsys.stderr.write({dit})\nsys.exit(4)");
            let (issue, _) = banc.vague(&banc.profil(&suite, ""));
            assert!(refusee("a", &issue, 7023).contains("is in its answer or its error"), "{dit}");
        }
        // Tuée à son délai.
        let suite = "sys.stderr.write(json.loads(ligne)['cle'] + 'y' * 3990)\nsys.stderr.flush()\ntime.sleep(300)";
        let (issue, _) = banc.vague(&banc.profil(suite, "delai_main = 10\n"));
        assert!(refusee("a", &issue, 7023).contains("is in its answer or its error"));
        // Une main sans preuve à rejouer, qui n'annonce pas la sienne.
        let suite = "rendre(result=json.loads(ligne)['cle'] + 'y' * 3990)";
        let copies = Plan::copies("objectif", None, 1);
        let (_, issues) = lancer(&banc.depot, &banc.kraken, &banc.profil(suite, ""), &copies, BAIL).unwrap();
        assert!(refusee("la copie", &issues[0].1, 7023).contains("is in its answer or its error"));
        // Rien n'en reste au fil, pas même un bout.
        let fil = fs::read_to_string(banc.kraken.join("fil.jsonl")).unwrap();
        assert!(!fil.contains("4yyy"), "un bout de la clé est au fil");
        banc.cle_nulle_part();
    });
}

#[test]
fn la_fin_d_une_cle_qui_commence_par_un_blanc_refuse_la_tache_meme_ce_blanc_ote() {
    dans_son_environnement(|banc| {
        // Les seize derniers signes de cette clé, que Lydite cherche, commencent par un blanc. Ôté d'autour des erreurs
        // de la main, ou de la raison d'une impossible, il manquerait à la recherche.
        let cle = "leurre-de-la-cle fournisseur-123";
        let mut issues = Vec::new();
        for suite in [
            "sys.stderr.write(cle[-16:] + '\\n')\nsys.exit(4)",
            "travailler()\nrendre(result='IMPOSSIBLE:' + cle[-16:])",
        ] {
            let mut profil = banc.profil(&format!("cle = json.loads(ligne)['cle']\n{suite}"), "");
            profil.fournir(|_| Some(cle.into())).unwrap();
            issues.push(banc.vague(&profil).0);
        }
        let refusees = issues.iter().filter(|issue| issue.as_ref().is_err_and(|dit| dit.starts_with("refused (7023)")));
        assert_eq!(refusees.count(), 2, "{issues:?}");
        assert!(!fs::read_to_string(banc.kraken.join("fil.jsonl")).unwrap().contains("fournisseur-123"));
    });
}

#[test]
fn une_preuve_coupee_au_milieu_de_la_cle_refuse_encore_la_tache() {
    dans_son_environnement(|banc| {
        // La main laisse la clé dans un fichier que git ignore, où Lydite ne la cherche pas, et sa preuve l'affiche.
        fs::write(banc.depot.join(".git/info/exclude"), "cache.txt\n").unwrap();
        let suite = "travailler()\nopen('cache.txt', 'w').write(json.loads(ligne)['cle'] + 'y' * 3990)\nrendre()";
        let profil = banc.profil(suite, "delai_preuve = 10\n");
        for fin in ["exit 0", "exit 1", "sleep 60"] {
            let preuve = format!("preuve : cat cache.txt && {fin}");
            let plan =
                ["plan 1", "objectif : o", "preuve : exit 0", "tache a", "fichiers : a.txt", &preuve, "    Change."];
            let (_, issues) = lancer(&banc.depot, &banc.kraken, &profil, &super::plan(&plan), BAIL).unwrap();
            assert!(refusee("a", &issues[0].1, 7023).contains("is in the output of its proof"), "{fin}");
        }
        assert!(!fs::read_to_string(banc.kraken.join("fil.jsonl")).unwrap().contains("4yyy"));
    });
}

#[test]
fn la_cle_que_dit_une_preuve_rejouee_a_la_fusion_defait_la_fusion_et_n_entre_pas_au_fil() {
    dans_son_environnement(|banc| {
        // La main laisse la clé en deux morceaux, où rien ne la reconnaît ; dans le dossier de la vague seulement, la
        // preuve les rassemble, puis imprime assez pour que la coupe tombe dedans.
        let suite = "cle = json.loads(ligne)['cle']\nopen('a.txt', 'w').write(cle[:28])\n\
                     open('b.txt', 'w').write(cle[28:])\nrendre()";
        let profil = banc.profil(suite, "");
        let dire = "case $PWD in */vague-*) cat a.txt b.txt; head -c 3990 /dev/zero | tr '\\0' y ;; esac";
        let rouge = format!("{dire}; case $PWD in */vague-*) test ! -e b.txt ;; esac");
        let (vague, propre) = (|preuve: &str| format!("preuve : {preuve}"), "exit 0".to_string());
        for (de_la_vague, de_la_tache, lieu) in [
            (dire.to_string(), propre.clone(), "the wave's proof"),
            (rouge.clone(), propre, "the wave's proof"),
            ("exit 0".into(), dire.to_string(), "the proof of task a"),
            ("exit 0".into(), rouge, "the proof of task a"),
        ] {
            let lignes = [
                "plan 1".to_string(),
                "objectif : o".into(),
                vague(&de_la_vague),
                "tache a".into(),
                "fichiers : a.txt b.txt".into(),
                vague(&de_la_tache),
                "    Change.".into(),
            ];
            let lignes: Vec<&str> = lignes.iter().map(String::as_str).collect();
            let base = git(&banc.depot, &["rev-parse", "HEAD"]);
            let plan = super::plan(&lignes);
            let liens = Liens { sans_essai: true, ..Liens::default() };
            let menee = lancer_avec(&banc.depot, &banc.kraken, &profil, &plan, BAIL, &base, liens).unwrap();
            let texte = refusee("a", &menee.issues[0].1, 7023);
            assert!(texte.contains(&format!("is in the output of {lieu}, replayed after the merge of a")), "{texte}");
            assert!(texte.contains(VARIABLE) && !texte.contains(CLE), "{texte}");
            assert_eq!(menee.tete.as_deref(), Some(base.as_str()), "la branche n'a pas bougé");
        }
        let fil = fs::read_to_string(banc.kraken.join("fil.jsonl")).unwrap();
        assert!(!fil.contains("1234y") && !fil.contains(CLE), "la clé est au fil");
        assert!(!fil.contains(r#""type":"vague.fusion""#), "aucune fusion ne se note");
    });
}

#[test]
fn un_retour_rate_apres_la_cle_garde_son_refus_et_ne_dit_pas_la_cle() {
    dans_son_environnement(|banc| {
        // Un dossier au nom de la clé, que `git clean` ne peut pas vider : ce que git en dit porte la clé.
        let suite = "cle = json.loads(ligne)['cle']\nopen('p1.txt', 'w').write(cle[:28])\n\
                     open('p2.txt', 'w').write(cle[28:])\nrendre()";
        let plan = [
            "plan 1",
            "objectif : o",
            "preuve : test ! -e p1.txt || { d=$(cat p1.txt p2.txt); echo $d; mkdir $d; touch $d/f; chmod 555 $d; }",
            "tache a",
            "fichiers : p1.txt p2.txt",
            "preuve : exit 0",
            "    Change.",
        ];
        let profil = banc.profil(suite, "");
        let (_, issues) = lancer(&banc.depot, &banc.kraken, &profil, &super::plan(&plan), BAIL).unwrap();
        for ferme in trouves(&banc.kraken.join("bacs"), &|nom| nom == "f") {
            fs::set_permissions(ferme.parent().unwrap(), fs::Permissions::from_mode(0o755)).unwrap();
        }
        // Sous root, rien n'arrête `git clean` : le refus est le même, et ne parle pas du retour.
        let texte = refusee("a", &issues[0].1, 7023);
        if !texte.contains("does not return to its head") {
            eprintln!("le retour n'a pas raté : cet essai n'en prouve rien (root ?)");
        }
        assert!(texte.contains("Revoke this key at your provider") && !texte.contains(CLE), "{texte}");
        assert!(!fs::read_to_string(banc.kraken.join("fil.jsonl")).unwrap().contains(CLE), "la clé est au fil");
    });
}

#[test]
fn un_assemblage_ferme_ne_redit_pas_la_cle() {
    dans_son_environnement(|banc| {
        fs::write(banc.depot.join("p.txt"), CLE).unwrap();
        git(&banc.depot, &["add", "p.txt"]);
        git(&banc.depot, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "la base porte la clé"]);
        let profil = banc.profil("rendre()", "");
        let base = git(&banc.depot, &["rev-parse", "HEAD"]);
        // La preuve, muette ou non, laisse à la fusion un dossier au nom de la clé, que git ne peut pas retirer, puis
        // rougit.
        let cas = [
            ("v", "", Code::PreuveRouge, Code::AssemblageFerme),
            ("w", "echo $d; ", Code::CleTrouvee, Code::CleTrouvee),
        ];
        for (vague, dit, retour, ferme) in cas {
            let preuve =
                format!("test ! -e neuf.txt || {{ d=$(cat p.txt); {dit}mkdir $d; touch $d/f; chmod 555 $d; exit 1; }}");
            let mut assemblage = assemblage::ouvrir(&banc.depot, &banc.kraken, &profil, vague, &base, &preuve).unwrap();
            let bac = bac(&banc.depot, &banc.kraken, &format!("main-{vague}-1"), &base).unwrap();
            fs::write(bac.join("neuf.txt"), "x\n").unwrap();
            let refus =
                ["a", "b"].map(|id| assemblage.fusionner(&bac, &base, id, None, 1, |_, _| Ok(())).1.unwrap_err());
            for laisse in trouves(&banc.kraken.join("bacs"), &|nom| nom == "f") {
                fs::set_permissions(laisse.parent().unwrap(), fs::Permissions::from_mode(0o755)).unwrap();
            }
            assert!(refus.iter().all(|refus| !refus.to_string().contains(CLE)), "{refus:?}");
            // Sous root, `git clean` retire tout, et l'assemblage ne se ferme pas.
            if refus[1].code == Code::AssemblageFerme {
                assert_eq!(refus[0].code, ferme);
                assert!(refus.iter().all(|refus| refus.preuve.contains("[key]")), "{refus:?}");
            } else {
                assert_eq!(refus[0].code, retour);
                eprintln!("l'assemblage ne s'est pas fermé : cet essai n'en prouve rien (root ?)");
            }
        }
    });
}

#[test]
fn un_refus_de_la_fusion_ne_dit_pas_la_cle_quand_le_retour_reussit() {
    dans_son_environnement(|banc| {
        let profil = banc.profil("rendre()", "");
        let base = git(&banc.depot, &["rev-parse", "HEAD"]);
        let mut assemblage = assemblage::ouvrir(&banc.depot, &banc.kraken, &profil, "v", &base, "exit 0").unwrap();
        let bac = bac(&banc.depot, &banc.kraken, "main-v-1", &base).unwrap();
        fs::write(bac.join("neuf.txt"), "x\n").unwrap();
        let rate = |_: &str, _: &str| Err(std::io::Error::other(CLE));
        let refus = assemblage.fusionner(&bac, &base, "a", None, 1, rate).1.unwrap_err();
        assert!(refus.code == Code::FilInjoignable && refus.preuve.contains("[key]"), "{refus}");
        assert!(!refus.to_string().contains(CLE), "{refus}");
    });
}

#[test]
fn une_cle_que_la_base_porte_se_masque_dans_le_refus_de_sa_preuve() {
    dans_son_environnement(|banc| {
        fs::write(banc.depot.join("a.txt"), format!("{CLE}{}", "y".repeat(3990))).unwrap();
        git(&banc.depot, &["add", "a.txt"]);
        git(&banc.depot, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "une clé"]);
        let plan = ["plan 1", "objectif : o", "preuve : cat a.txt; exit 1", "tache a", "fichiers : a.txt", "    C."];
        let profil = banc.profil("rendre()", "");
        let refus = lancer(&banc.depot, &banc.kraken, &profil, &super::plan(&plan), BAIL).err().unwrap();
        assert!(refus.code == Code::BaseDitLaCle && refus.preuve.contains("[key]yyy"), "{refus}");
        assert!(!refus.preuve.contains("1234y"), "{refus}");
        // Verte, elle laisse un fichier qui porte ce nom.
        let plan = [&["plan 1", "objectif : o", "preuve : touch \"reste-$(head -c 36 a.txt)\""], &plan[3..]].concat();
        let refus = lancer(&banc.depot, &banc.kraken, &profil, &super::plan(&plan), BAIL).err().unwrap();
        assert!(refus.code == Code::BaseRouge && refus.preuve.contains("reste-[key]"), "{refus}");
    });
}

#[test]
fn une_sortie_sans_fin_ne_remplit_pas_la_memoire_et_le_resultat_se_lit_encore() {
    dans_son_environnement(|banc| {
        // 128 Mo sur une seule ligne, puis des lignes que Lydite ignore, puis le résultat.
        let suite = "travailler()\nfor _ in range(128):\n    sys.stdout.write('x' * (1 << 20))\n\
                     print()\nprint('[1, 2]')\nprint(json.dumps({'type': 'assistant'}))\nrendre()";
        assemblee("a", &banc.vague(&banc.profil(suite, "")).0);
        // Le plus haut de la mémoire de ce processus, en kilo-octets : bien moins que ce qu'une main écrit.
        let pic = || -> u64 {
            let memoire = fs::read_to_string("/proc/self/status").unwrap();
            let pic = memoire.lines().find_map(|ligne| ligne.strip_prefix("VmHWM:")).unwrap();
            pic.trim().trim_end_matches(" kB").parse().unwrap()
        };
        // De même ses erreurs, une ligne ou des centaines de milliers de courtes : seule leur fin reste. Et des lignes
        // courtes sur sa sortie, que Lydite ignore, ne s'amassent pas plus.
        for suite in [
            "sys.stderr.write('x' * (1 << 20))",
            "sys.stderr.write(('x' * 127 + '\\n') * (1 << 13))",
            "sys.stdout.write(('x' * 127 + '\\n') * (1 << 13))",
        ] {
            let suite = format!("for _ in range(128):\n    {suite}\nprint('la fin', file=sys.stderr)");
            let (_, notes) = banc.vague(&banc.profil(&suite, ""));
            assert!(fins(&notes).last().unwrap().trim_end().ends_with("la fin"));
        }
        // Et des résultats redits, dont Lydite ne garde que le premier : la main est prise sur lui.
        let suite = "travailler()\nfor n in range(128):\n    \
                     rendre(result='x' * (1 << 20), usage={'input_tokens': 1000 + n, 'output_tokens': 1000})";
        let (issue, notes) = banc.vague(&banc.profil(suite, ""));
        assemblee("a", &issue);
        assert_eq!(usages(&notes).last(), Some(&(1000, 1500)));
        let pic = pic();
        assert!(pic < 100_000, "un pic de {pic} ko");
    });
}

#[test]
fn une_main_dont_le_mur_ne_se_forme_pas_n_est_jamais_partie_et_ne_laisse_rien() {
    dans_son_environnement(|banc| {
        const ABSENT: &str = "python-qui-n-existe-pas";
        let script = format!("{DEBUT}travailler()\nrendre()\n");
        // Le mur ne se monte pas, le programme n'est pas dans le mur, puis le filtre ne part pas.
        for (marque, programme, dit) in [
            (Some("casse"), "python3", "hand: its wall did not start it (exit status: 1)\nbwrap: rien ne se monte"),
            (None, ABSENT, "hand: its wall did not start it (exit status: 127)"),
            (Some("muet"), "python3", "hand: the network filter "),
        ] {
            let profil = banc.profil_par(programme, &script, "");
            let marque = marque.map(|marque| banc.racine.join("faux").join(marque));
            marque.iter().for_each(|marque| fs::write(marque, "bwrap: rien ne se monte\n").unwrap());
            let (issue, notes) = banc.vague(&profil);
            marque.iter().for_each(|marque| fs::remove_file(marque).unwrap());
            assert!(issue.is_err());
            let fin = *fins(&notes).last().unwrap();
            assert!(fin.starts_with(dit), "{dit} : {fin}");
            assert_eq!(fin.contains("python-qui-n-existe-pas is not in the wall"), programme == ABSENT, "{fin}");
            assert_eq!((usages(&notes), banc.lire("recu.txt")), (Vec::new(), String::new()), "{dit}");
            let restes = trouves(&banc.kraken, &|nom| {
                nom.ends_with(".conducteur") || nom.ends_with(".net") || nom.ends_with(".bpf")
            });
            assert!(restes.is_empty(), "{dit} : {restes:?}");
        }
    });
}

#[test]
fn une_main_dont_le_conducteur_ne_se_copie_pas_n_est_jamais_partie() {
    dans_son_environnement(|banc| {
        let profil = banc.profil("rendre()", "");
        let bac = banc.racine.join("bac-sans-copie");
        fs::create_dir(&bac).unwrap();
        // La copie va à côté du journal de la preuve, dont le dossier manque.
        let journal = banc.kraken.join("absent").join("verif-v-1-1.tmp");
        let (constat, _, verdict, _) = tenter(
            &profil,
            &bac,
            "Faire",
            None,
            None,
            &journal,
            None,
            None,
            None,
            None,
            &|| {},
            &mut CleVue::default(),
        );
        assert!(constat.unwrap().jamais_partie);
        assert!(verdict.is_err_and(|echec| echec.texte().contains("is not copied to")));
        assert_eq!((banc.murs().len(), banc.lire("recu.txt")), (0, String::new()));
    });
}

#[test]
fn un_mur_refuse_avant_de_se_former_ne_laisse_pas_son_temporaire() {
    dans_son_environnement(|banc| {
        // Un lien qui mène à lui-même, que le disque ne sait pas suivre : le mur s'arrête, son temporaire déjà créé.
        let boucle = banc.racine.join("agent/boucle");
        std::os::unix::fs::symlink("boucle", &boucle).unwrap();
        let profil = banc.profil("rendre()", &format!("lecture = {}\n", boucle.display()));
        let bac = banc.racine.join("bac-au-mur-refuse");
        fs::create_dir(&bac).unwrap();
        let journal = banc.kraken.join("verif-v-1-1.tmp");
        let (constat, _, verdict, _) = tenter(
            &profil,
            &bac,
            "Faire",
            None,
            None,
            &journal,
            None,
            None,
            None,
            None,
            &|| {},
            &mut CleVue::default(),
        );
        assert!(constat.unwrap().jamais_partie);
        // C'est bien ce lien qui l'arrête, et non un refus d'avant la création du temporaire.
        let lien = boucle.display().to_string();
        assert!(verdict.is_err_and(|echec| echec.texte().contains(&lien)), "{lien}");
        assert_eq!((banc.murs().len(), temporaire_de(&bac).unwrap().exists()), (0, false));
    });
}

#[test]
fn un_filtre_mort_se_dit_dans_l_erreur_de_la_main() {
    dans_son_environnement(|banc| {
        let profil = banc.profil("time.sleep(1)\nsys.exit(1)", "");
        fs::write(banc.racine.join("faux/mort"), "").unwrap();
        let (_, notes) = banc.vague(&profil);
        let fin = fins(&notes)[0];
        assert!(fin.contains("the network filter stopped before the hand did (exit status: 3)"), "{fin}");
        assert!(fin.contains("le filtre tombe"), "{fin}");
    });
}

#[test]
fn une_main_qui_juge_trouve_lydite_en_tete_de_son_path() {
    dans_son_environnement(|banc| {
        let profil = banc.profil("rendre()", "");
        let bac = banc.racine.join("bac-du-juge");
        fs::create_dir(&bac).unwrap();
        let juge: Juge<'_> = &|_| Ok(());
        let journal = banc.kraken.join("verif-v-1-1.tmp");
        let (constat, _, verdict, _) = tenter(
            &profil,
            &bac,
            "Relire",
            Some("lydite remarques R"),
            None,
            &journal,
            Some(juge),
            None,
            None,
            None,
            &|| {},
            &mut CleVue::default(),
        );
        assert!(verdict.is_ok() && !constat.unwrap().jamais_partie, "{verdict:?}");
        let recus = banc.recus();
        let path = texte(&recus[0], "env/PATH");
        let exe = env::current_exe().unwrap();
        let herite = env::var_os("PATH").unwrap();
        let absolus = env::split_paths(&herite).filter(|dossier| dossier.is_absolute());
        let attendu = env::join_paths([exe.parent().unwrap().to_path_buf()].into_iter().chain(absolus)).unwrap();
        assert_eq!(path, attendu.to_str().unwrap());
        // Son dossier temporaire s'est effacé avec elle.
        assert!(!temporaire_de(&bac).unwrap().exists());
    });
}

#[test]
fn une_main_dont_le_fil_d_execution_panique_vaut_son_plafond() {
    dans_son_environnement(|banc| {
        let profil = banc.profil("rendre()", "");
        let base = git(&banc.depot, &["rev-parse", "HEAD"]);
        let juge = |_: &Path| -> Result<(), String> { panic!("boum") };
        let liens = Liens { juge: Some(&juge), ..Liens::default() };
        let plan = Plan::copies("objectif", None, 1);
        let menee = lancer_avec(&banc.depot, &banc.kraken, &profil, &plan, BAIL, &base, liens).unwrap();
        assert!(menee.issues[0].1.is_err());
        let notes = fil(&banc.kraken);
        assert_eq!(fins(&notes)[0], "the hand panicked: boum");
        assert_eq!(usages(&notes), [(0, PLAFOND); 2]);
    });
}

#[test]
fn un_bac_dont_la_tete_a_bouge_n_est_pas_pris() {
    dans_son_environnement(|banc| {
        // Le vrai mur ferme le git commun en écriture ; le faux non, et la main y commite.
        let suite = "travailler()\nos.system('git add -A && git -c user.name=m -c user.email=m@m commit -qm main')\n\
                     rendre()";
        let (issue, notes) = banc.vague(&banc.profil(suite, ""));
        assert!(issue.is_err());
        assert!(fins(&notes)[0].contains("and the hand left from"), "{:?}", fins(&notes));
    });
}

/// Le vrai `bwrap` et le vrai `lydite-reseau`, pour les cas de la grille.
fn les_vrais(_: &Path) -> [PathBuf; 2] {
    assert_eq!(env::var("LYDITE_GRILLE").as_deref(), Ok("natif"), "la grille est éteinte");
    [PathBuf::from("bwrap"), env::var_os("LYDITE_RESEAU").expect("LYDITE_RESEAU nomme le vrai filtre").into()]
}

/// Un script d'essai qui essaie un geste, et dit l'erreur du système.
const ESSAYER: &str = r#"
import errno, hashlib, os, sys, time, json
def essayer(geste):
    try:
        geste()
        return "FAIT"
    except OSError as erreur:
        return errno.errorcode[erreur.errno]
def renommer_ce_qui_mene_a(chemin):
    dits, dossier = [], os.path.dirname(chemin)
    while dossier != "/":
        dits.append("renommer : " + essayer(lambda: os.rename(dossier, dossier + "-autre")))
        dossier = os.path.dirname(dossier)
    return dits
def finir(dits):
    open("a.txt", "w").write("\n".join(dits) + "\n")
    print(json.dumps({"type": "result", "subtype": "success", "is_error": False, "result": "fait", "duration_ms": 5,
                      "num_turns": 1, "usage": {"input_tokens": 1, "output_tokens": 1}}), flush=True)
"#;

/// Chaque dossier qui mène à `chemin` a refusé de se renommer : c'est un montage, et le dernier, une entrée de la
/// racine, est en lecture seule.
fn tous_tenus(renommes: &[&str], chemin: &Path) {
    assert_eq!(renommes.len(), chemin.ancestors().count() - 2, "{renommes:?}");
    let (entree, montages) = renommes.split_last().unwrap();
    assert!(*entree == "renommer : EROFS" && montages.iter().all(|dit| *dit == "renommer : EBUSY"), "{renommes:?}");
}

/// M10 de la grille : un script d'essai tient la place de la main, sans modèle,
/// une fausse clé en main. Pendant qu'il tourne, l'essai remplace le fichier d'origine, dans un dossier que
/// `lecture` ouvre. Le script se relance par son chemin : il y retrouve ce qui a été accepté, ne peut ni l'écrire ni
/// l'ôter, ni renommer un dossier qui y mène.
#[test]
#[ignore = "demande bwrap et LYDITE_RESEAU : LYDITE_GRILLE=natif cargo test natif_m1 -- --ignored"]
fn natif_m10_le_script_accepte_tourne_meme_change_et_ne_s_ecrit_pas() {
    dans_l_environnement(les_vrais, &["--ignored"], |banc| {
        const AUTRE: &str = "raise SystemExit(9)\n";
        // Tout ce qu'il a à dire, il l'écrit dans le bac : le mur lui ferme le reste.
        let script = r#"
if len(sys.argv) == 1:
    ligne = sys.stdin.readline()
    open("parti", "w").close()
    fin = time.monotonic() + 20
    while not os.path.exists("change") and time.monotonic() < fin:
        time.sleep(0.05)
    os.execv(sys.executable, [sys.executable, "-I", os.path.abspath(__file__), "encore"])
dits = ["neuf", "change vu : " + str(os.path.exists("change")),
        "ecrire : " + essayer(lambda: open(__file__, "a").close()), "oter : " + essayer(lambda: os.remove(__file__))]
dits += renommer_ce_qui_mene_a(__file__)
dits.append("relu : " + hashlib.sha256(open(__file__, "rb").read()).hexdigest())
os.remove("parti")
os.remove("change")
finir(dits)
"#;
        let script = format!("{ESSAYER}{script}");
        let profil = banc.profil_de(&script, &format!("lecture = {}\n", banc.racine.join("agent").display()));
        let (issue, notes) = thread::scope(|s| {
            s.spawn(|| {
                let depart = Instant::now();
                while depart.elapsed() < DELAI {
                    let bacs = banc.kraken.join("bacs");
                    let partis = if bacs.exists() { trouves(&bacs, &|nom| nom == "parti") } else { Vec::new() };
                    if let Some(parti) = partis.first() {
                        let neuf = banc.racine.join("agent/neuf");
                        fs::write(&neuf, AUTRE).unwrap();
                        fs::rename(&neuf, banc.conducteur()).unwrap();
                        return fs::write(parti.with_file_name("change"), "").unwrap();
                    }
                    thread::sleep(Duration::from_millis(20));
                }
            });
            banc.vague(&profil)
        });
        assert!(issue.is_ok(), "{issue:?} : {:?}", fins(&notes));
        let rendu = git(&banc.depot, &["show", &format!("{}:a.txt", sha_de_la_main(&notes))]);
        let rendu: Vec<&str> = rendu.lines().collect();
        assert_eq!(rendu[..4], ["neuf", "change vu : True", "ecrire : EROFS", "oter : EBUSY"]);
        // Aucun dossier qui mène à sa copie ne se renomme, et son chemin montre toujours ce qui a été accepté : les
        // octets du profil, avant le changement de l'essai.
        let (relu, renommes) = rendu[4..].split_last().unwrap();
        tous_tenus(renommes, &banc.kraken.join("copie"));
        assert_eq!(*relu, format!("relu : {}", hex(&sha256(script.as_bytes()))));
        // L'original n'a que le changement de l'essai, et la copie s'est effacée.
        assert_eq!(banc.lire("agent/conducteur.py"), AUTRE);
        assert!(trouves(&banc.kraken, &|nom| nom.ends_with(".conducteur")).is_empty());
    });
}

/// M11 : aucun dossier qui mène à ce que `lecture` ouvre, ni au bac, ne se renomme ; et tous deux servent encore.
#[test]
#[ignore = "demande bwrap et LYDITE_RESEAU : LYDITE_GRILLE=natif cargo test natif_m1 -- --ignored"]
fn natif_m11_aucun_dossier_qui_mene_a_l_agent_ni_au_bac_ne_se_renomme() {
    dans_l_environnement(les_vrais, &["--ignored"], |banc| {
        let agent = banc.racine.join("agent/code/v1");
        fs::create_dir_all(&agent).unwrap();
        fs::write(agent.join("outil.txt"), "le code de l'agent").unwrap();
        let script = format!(
            "{ESSAYER}\nagent = '{}'\nsys.stdin.readline()\ndits = ['neuf'] + renommer_ce_qui_mene_a(agent)\n\
             dits += ['puis'] + renommer_ce_qui_mene_a(os.getcwd())\n\
             finir(dits + [open(agent + '/outil.txt').read(), os.getcwd()])",
            agent.display()
        );
        let profil = banc.profil_de(&script, &format!("lecture = {}\n", agent.display()));
        let (issue, notes) = banc.vague(&profil);
        assert!(issue.is_ok(), "{issue:?} : {:?}", fins(&notes));
        let rendu = git(&banc.depot, &["show", &format!("{}:a.txt", sha_de_la_main(&notes))]);
        let rendu: Vec<&str> = rendu.lines().collect();
        // Son dossier de travail s'écrit encore : ce compte rendu y est. Et l'agent se relit.
        let [_, dits @ .., lu, bac] = &rendu[..] else { panic!("{rendu:?}") };
        let mut listes = dits.split(|dit| *dit == "puis");
        tous_tenus(listes.next().unwrap(), &agent);
        assert!(bac.starts_with(&banc.kraken.join("bacs").display().to_string()), "{rendu:?}");
        tous_tenus(listes.next().unwrap(), Path::new(bac));
        assert_eq!(*lu, "le code de l'agent");
        assert!(agent.is_dir() && banc.kraken.join("bacs").is_dir());
    });
}

/// M13 : le script d'essai demande au système une paire de sockets en datagrammes, refusée, puis une en flux, permise.
#[test]
#[ignore = "demande bwrap et LYDITE_RESEAU : LYDITE_GRILLE=natif cargo test natif_m1 -- --ignored"]
fn natif_m13_une_paire_de_sockets_en_datagrammes_est_refusee_et_une_en_flux_permise() {
    dans_l_environnement(les_vrais, &["--ignored"], |banc| {
        let script = format!(
            "{ESSAYER}\nimport socket\nsys.stdin.readline()\ndef paire(sorte):\n    \
             for bout in socket.socketpair(socket.AF_UNIX, sorte): bout.close()\n\
             finir(['neuf', 'datagrammes : ' + essayer(lambda: paire(socket.SOCK_DGRAM)), \
             'flux : ' + essayer(lambda: paire(socket.SOCK_STREAM))])"
        );
        let (issue, notes) = banc.vague(&banc.profil_de(&script, ""));
        assert!(issue.is_ok(), "{issue:?} : {:?}", fins(&notes));
        let rendu = git(&banc.depot, &["show", &format!("{}:a.txt", sha_de_la_main(&notes))]);
        assert_eq!(rendu.lines().collect::<Vec<_>>(), ["neuf", "datagrammes : EPERM", "flux : FAIT"]);
    });
}
