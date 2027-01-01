//! L'essai à blanc du conducteur au lancement : avant la première main, une seule fois, le dossier déjà tenu.

use super::*;
use crate::branchements::dossier::VERROU;

const PLAN: [&str; 6] =
    ["plan 1", "objectif : o", "preuve : exit 0", "tache a", "fichiers : a.txt", "    Change a.txt."];

/// La première vague d'un lancement, telle que la ligne de commande l'ouvre.
fn lancer_a_blanc(banc: &Banc, suite: &str) -> Result<Menee, Refus> {
    let profil = banc.profil(&format!("a_blanc = '--check' in sys.argv\n{suite}"), "");
    let (plan, base) = (super::super::plan(&PLAN), git(&banc.depot, &["rev-parse", "HEAD"]));
    lancer_avec(&banc.depot, &banc.kraken, &profil, &plan, BAIL, &base, Liens::default())
}

/// Les arguments du conducteur à chacun de ses départs, après son chemin.
fn departs(banc: &Banc) -> Vec<usize> {
    let argv = |recu: &Json| if let Json::Liste(argv) = champ(recu, "argv") { argv.len() - 1 } else { 0 };
    banc.recus().iter().map(argv).collect()
}

#[test]
fn un_lancement_essaie_son_conducteur_une_fois_avant_sa_main_et_note_ses_versions() {
    dans_son_environnement(|banc| {
        let menee = lancer_a_blanc(
            banc,
            "if a_blanc: rendre(found='1.0.9' + 'x' * 300, tried='1.0.8')\nelse:\n    travailler()\n    rendre()",
        )
        .unwrap();
        assemblee("a", &menee.issues[0].1);
        assert_eq!(departs(banc), [1, 0], "`--check`, puis la main");
        let brut = fs::read_to_string(banc.kraken.join("fil.jsonl")).unwrap();
        let ligne = brut.lines().find(|ligne| ligne.contains(r#""type":"vague.lancement""#)).unwrap();
        let trouvee = format!("1.0.9{}", "x".repeat(195));
        assert!(ligne.ends_with(&format!(r#","plan":null,"found":"{trouvee}","tried":"1.0.8"}}"#)), "{ligne}");
    });
}

#[test]
fn un_conducteur_qui_ne_part_pas_arrete_le_lancement_avant_toute_vague() {
    dans_son_environnement(|banc| {
        let suite = "if a_blanc: rendre(is_error=True, subtype='error_during_execution', result='sans agent')";
        let refus = lancer_a_blanc(banc, suite).err().unwrap();
        assert_eq!(refus.code, Code::ConducteurNePartPas, "{refus}");
        assert!(refus.preuve.contains("sans agent"), "{refus}");
        fs::write(banc.racine.join("faux/casse"), "le mur casse\n").unwrap();
        assert_eq!(lancer_a_blanc(banc, suite).err().unwrap().code, Code::MurRefuse);
        assert!(!banc.kraken.join("fil.jsonl").exists(), "aucune vague ne s'est ouverte");
        assert_eq!(departs(banc), [1]);
    });
}

/// Lydite ne lui donne pas la clé à cet essai : elle vient d'ailleurs, et une main la montrerait aussi.
#[test]
fn un_conducteur_qui_montre_la_cle_a_son_essai_arrete_le_lancement_et_dit_de_la_revoquer() {
    dans_son_environnement(|banc| {
        let bout = &CLE[CLE.len() - 16..];
        for suite in [
            format!("print('{CLE}', file=sys.stderr)\nrendre(found='1')"),
            format!("print('{CLE}')\nrendre(found='1')"),
            format!("rendre(found='{bout}'.encode('utf-16-be').decode())"),
            format!("rendre(result='{bout}'.encode('utf-16-be').decode())"),
            format!("print('{CLE}', file=sys.stderr)\nrendre(is_error=True, subtype='error_during_execution')"),
        ] {
            let refus = lancer_a_blanc(banc, &suite).err().unwrap();
            assert_eq!(refus.code, Code::ConducteurNePartPas, "{suite} : {refus}");
            assert!(refus.preuve.contains(&format!("which {VARIABLE} holds, in its check")), "{suite} : {refus}");
            assert!(refus.correction.starts_with("Revoke this key at your provider"), "{suite} : {refus}");
            assert!(!refus.to_string().contains(bout), "{refus}");
        }
        // Dans le nom d'un hôte, que le filtre écrit en minuscules.
        fs::write(banc.racine.join("faux/hote"), format!("{CLE}.exemple.test filtre\n")).unwrap();
        let refus = lancer_a_blanc(banc, "rendre(found='1')").err().unwrap();
        assert!(refus.correction.starts_with("Revoke this key at your provider"), "{refus}");
        assert!(!banc.kraken.join("fil.jsonl").exists(), "aucune vague ne s'est ouverte");
    });
}

/// `lydite wait` et `lydite stop` voient le lancement pendant son essai, et un arrêt demandé alors se lit après lui.
#[test]
fn l_essai_se_joue_le_dossier_tenu_et_un_arret_demande_pendant_lui_arrete_le_lancement() {
    dans_son_environnement(|banc| {
        let suite = format!(
            "import fcntl\nlibre = True\n\
             try: fcntl.flock(open(ici + \"/l'a/{VERROU}\"), fcntl.LOCK_EX | fcntl.LOCK_NB)\n\
             except OSError: libre = False\nopen(ici + '/libre.txt', 'w').write(str(libre))\n\
             open(ici + \"/l'a/profils/arret\", 'w').close()\nrendre()"
        );
        let refus = lancer_a_blanc(banc, &suite).err().unwrap();
        assert_eq!(refus.code, Code::ArretAvantLaVague, "{refus}");
        assert_eq!(banc.lire("libre.txt"), "False");
        assert_eq!(departs(banc), [1]);
    });
}

#[test]
fn une_version_inconnue_une_autre_ou_un_lien_se_disent_avant_la_main() {
    let essai = |trouvee: Option<&str>, essayee: Option<&str>| crate::branchements::muree::Essai {
        trouvee: trouvee.map(String::from),
        essayee: essayee.map(String::from),
        liens: Vec::new(),
    };
    for dit in [essai(Some("1.0.9"), Some("1.0.8")), essai(None, Some("1")), essai(None, None)] {
        assert!(dit.surprend(), "{dit:?}");
    }
    for muet in [essai(Some("1.0.8"), Some("1.0.8")), essai(Some("1"), None)] {
        assert!(!muet.surprend(), "{muet:?}");
    }
    let liens = vec![(PathBuf::from("/a"), PathBuf::from("/b"))];
    assert!(crate::branchements::muree::Essai { liens, ..essai(Some("1"), None) }.surprend());
}
