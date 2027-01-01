//! Le profil d'une main qui n'est pas Claude Code (`sorte = commande`), lu par le binaire : `lydite accept`, `lydite
//! profile` et `lydite launch` disent chaque faute avec sa ligne et sa règle, et un profil juste se relit sans qu'aucun
//! défaut de Claude Code n'y revienne. Les mêmes lignes sous `sorte = claude` gardent leur réponse d'avant. Rien de ce
//! que ces profils nomment n'est lancé, et seul le conducteur se lit, pour l'accord qui le couvre : le départ d'une
//! main se juge dans `tests/porte.rs`, et sa course dans `tests/ouverte.rs`.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

/// Un nom de modèle comme un fournisseur en donne : une majuscule, `/`, `_` et `:`, que Claude Code n'emploie pas.
const MODELE: &str = "Vendeur/Grand_Modele-1.5:libre";

/// Les huit clés qu'un profil de cette sorte donne toujours, dans l'ordre de [`juste`].
const OBLIGATOIRES: [&str; 8] = ["programme", "conducteur", "api", "cle", "modele", "prix", "plafond", "mur"];

/// Un chemin absolu pour le système qui joue l'essai, où il n'y a rien.
fn absolu(nom: &str) -> String {
    if cfg!(windows) { format!(r"C:\outils\{nom}") } else { format!("/outils/{nom}") }
}

/// Un profil juste : la sorte, puis ses huit clés obligatoires, et rien d'autre.
fn juste() -> String {
    format!(
        "sorte = commande\nprogramme = {}\nconducteur = {}\napi = https://api.exemple.test:8443/v1\n\
         cle = LYDITE_ESSAI_CLE\nmodele = {MODELE}\nprix = {MODELE} 0.30 1.20\nplafond = 0.50\nmur = natif\n",
        absolu("python"),
        absolu("conducteur.py")
    )
}

/// Le profil juste, la ligne de `cle` remplacée par `ligne`, et le numéro de cette ligne.
fn avec(cle: &str, ligne: &str) -> (String, usize) {
    let juste = juste();
    let est_elle = |l: &str| l.starts_with(&format!("{cle} = "));
    let rang = juste.lines().position(est_elle).unwrap_or_else(|| panic!("le profil juste a une ligne {cle}"));
    let lignes: Vec<&str> = juste.lines().map(|l| if est_elle(l) { ligne } else { l }).collect();
    (lignes.join("\n") + "\n", rang + 1)
}

/// Un dossier de Lydite jetable, à côté d'un dépôt git vide qu'un lancement viserait.
struct Essai {
    racine: PathBuf,
}

impl Essai {
    fn neuf(nom: &str) -> Essai {
        let racine = std::env::temp_dir().join(format!("lydite-commande-{nom}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&racine);
        let essai = Essai { racine };
        fs::create_dir_all(essai.racine.join("lydite").join("profils")).unwrap();
        fs::create_dir_all(essai.racine.join("depot")).unwrap();
        let init = Command::new("git").args(["init", "-q"]).current_dir(essai.racine.join("depot")).status();
        assert!(init.unwrap().success());
        essai
    }

    /// `lydite <args>`, sans rien de l'environnement de qui joue l'essai qui changerait sa réponse. `LYDITE_CLAUDE` et
    /// `LYDITE_BWRAP` nomment des programmes absents : aucun ne part.
    fn lydite(&self, args: &[&str]) -> Output {
        let mut commande = Command::new(env!("CARGO_BIN_EXE_lydite"));
        for (nom, _) in std::env::vars_os() {
            let lu = nom.to_string_lossy().to_uppercase();
            if ["LYDITE_", "CARGO_", "CLAUDE", "GIT_", "XDG_", "GH_"].iter().any(|debut| lu.starts_with(debut)) {
                commande.env_remove(&nom);
            }
        }
        let personnel = self.racine.join("personnel");
        commande.args(args).current_dir(self.racine.join("depot"));
        commande.env("HOME", &personnel).env("USERPROFILE", &personnel).env("LYDITE_ESSAI_CLE", "leurre");
        commande.env("LYDITE_DOSSIER", self.racine.join("lydite"));
        commande.env("LYDITE_CLAUDE", "claude-absent").env("LYDITE_BWRAP", self.racine.join("bwrap-absent"));
        commande.output().unwrap()
    }

    fn fichier(&self, nom: &str) -> PathBuf {
        self.racine.join("lydite").join("profils").join(format!("{nom}.profil"))
    }

    /// Accepte ce profil, qui doit être juste, et rend les rangées de `lydite profile`.
    fn relire(&self, nom: &str, texte: &str) -> Vec<String> {
        fs::write(self.fichier(nom), texte).unwrap();
        let [accepte, relu] = ["accept", "profile"].map(|commande| self.lydite(&[commande, nom]));
        assert_eq!(accepte.status.code(), Some(0), "{}\n{texte}", dit(&accepte));
        assert_eq!(relu.status.code(), Some(0), "{}\n{texte}", dit(&relu));
        String::from_utf8_lossy(&relu.stdout).lines().map(String::from).collect()
    }

    /// Ce profil est refusé à l'acceptation comme au lancement, sous ce code et par la même preuve, que cette fonction
    /// rend avec la correction ; aucune empreinte n'est écrite.
    fn refuse(&self, texte: &str, code: &str) -> (String, String) {
        fs::write(self.fichier("faux"), texte).unwrap();
        let [accepte, lance] = [&["accept", "faux"][..], &["launch", "faux", "objectif"]].map(|args| {
            let sortie = self.lydite(args);
            assert_eq!(sortie.status.code(), Some(2), "{args:?} : {}\n{texte}", dit(&sortie));
            String::from_utf8_lossy(&sortie.stderr).into_owned()
        });
        assert_eq!(accepte, lance, "le même refus à l'acceptation et au lancement\n{texte}");
        let lignes: Vec<&str> = accepte.lines().collect();
        let [tete, _, preuve, correction] = lignes[..] else { panic!("quatre lignes : {accepte}\n{texte}") };
        assert_eq!(tete, format!("lydite : {code}"), "{accepte}\n{texte}");
        assert!(!self.fichier("faux").with_extension("empreinte").exists(), "aucune empreinte\n{texte}");
        (preuve.trim_start().to_string(), correction.trim_start().to_string())
    }
}

impl Drop for Essai {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.racine);
    }
}

fn dit(sortie: &Output) -> String {
    let (dit, erreur) = (String::from_utf8_lossy(&sortie.stdout), String::from_utf8_lossy(&sortie.stderr));
    format!("code {:?}\nstdout : {dit}\nstderr : {erreur}", sortie.status.code())
}

#[test]
fn un_profil_juste_s_accepte_et_se_relit_sans_un_mot_de_claude_code() {
    let essai = Essai::neuf("juste");
    let rangees = essai.relire("hermes", &juste());
    assert_eq!(rangees[0], format!("profile: hermes ({})", essai.fichier("hermes").display()));
    assert!(rangees[1].starts_with("fingerprint: "), "{rangees:?}");
    let attendu = [
        "kind: `commande`, not Claude Code".to_string(),
        format!("program: {}; conductor: {}", absolu("python"), absolu("conducteur.py")),
        "provider: api.exemple.test:8443, its key in LYDITE_ESSAI_CLE".into(),
        // `relance` et `relecteur` se taisent : ils valent `modele`, jamais un modèle de Claude.
        format!("model: {MODELE}; retry: {MODELE}; reviewer: {MODELE}"),
        "wall: required".into(),
        "proof: replayed by Lydite's native wall (bubblewrap), inside the wall".into(),
        "ceiling per hand: $0.5".into(),
        "hand timeout: 3600 s".into(),
        "proof timeout: 300 s".into(),
    ];
    assert_eq!(rangees[2..], attendu);
}

#[test]
fn chaque_ligne_ecrite_se_relit_ou_que_soit_la_sorte() {
    let essai = Essai::neuf("entier");
    // La sorte en première ligne, juste après un BOM ; puis en dernière, sous des `\r` : les lignes d'avant elle se
    // jugent déjà comme celles de sa sorte.
    essai.relire("bom", &format!("\u{feff}{}", juste()));
    let autres = format!(
        "relance = Vendeur/Autre\nrelecteur = Tiers:Relecteur_2\nreseau = docs.exemple.test, x.api.exemple.test\n\
         lecture = {}\nproteges = Cargo.lock\ndelai_main = 1800\ndelai_preuve = 60\n",
        absolu("agent")
    );
    let prix = "Vendeur/Autre 1 2, Tiers:Relecteur_2 3 4 0.5 0.75";
    let sans_sorte = juste().replace("sorte = commande\n", "").replace("0.30 1.20", &format!("0.30 1.20, {prix}"));
    let texte = format!("{autres}{sans_sorte}sorte = commande\n").replace('\n', "\r\n");
    let rangees = essai.relire("entier", &texte);
    let modeles = format!("model: {MODELE}; retry: Vendeur/Autre; reviewer: Tiers:Relecteur_2");
    for rangee in [&modeles, "hand timeout: 1800 s", "proof timeout: 60 s"] {
        assert!(rangees.iter().any(|vue| vue == rangee), "{rangee} : {rangees:?}");
    }
}

#[test]
fn chaque_cle_obligatoire_qui_manque_est_nommee() {
    let essai = Essai::neuf("manque");
    let incomplet = "6010 lancer.profil_incomplet";
    for cle in OBLIGATOIRES {
        let (sans, _) = avec(cle, "# rien");
        let (preuve, correction) = essai.refuse(&sans, incomplet);
        let lieu = essai.fichier("faux").display().to_string();
        assert_eq!(preuve, format!("seen: {lieu} is of the kind `commande`, and does not give `{cle}`"));
        assert!(
            correction.contains(&format!("`{cle} = ")) && correction.ends_with("lydite accept faux."),
            "{correction}"
        );
    }
    // Toutes d'un coup, dans leur ordre : une seule lecture les dit. La sorte se reconnaît quels que soient les blancs
    // autour d'elle : prise pour Claude Code, sa main partirait.
    for seule in ["sorte = commande\n", "sorte=commande\n", "\tsorte\t=  commande \t\r\n"] {
        let (preuve, correction) = essai.refuse(seule, incomplet);
        assert!(preuve.ends_with(&format!("does not give `{}`", OBLIGATOIRES.join("`, `"))), "{seule:?} : {preuve}");
        assert!(OBLIGATOIRES.iter().all(|cle| correction.contains(&format!("`{cle} = "))), "{correction}");
    }
}

#[test]
fn chaque_modele_nomme_a_son_prix() {
    let essai = Essai::neuf("prix");
    let (_, ligne) = avec("prix", "");
    let sans_prix = [
        ("modele", avec("prix", "prix = Vendeur/Autre 1 2").0, MODELE),
        ("relance", format!("{}relance = Vendeur/Autre\n", juste()), "Vendeur/Autre"),
        ("relecteur", format!("{}relecteur = Vendeur/Autre\n", juste()), "Vendeur/Autre"),
    ];
    for (cle, texte, modele) in sans_prix {
        let (preuve, correction) = essai.refuse(&texte, "6010 lancer.profil_incomplet");
        let vu = format!("faux.profil:{ligne}: `prix` has no price for {modele}, which `{cle}` names");
        assert!(preuve.ends_with(&vu), "{cle} : {preuve}");
        assert!(correction.contains(&format!("`{modele} <input> <output>`")), "{cle} : {correction}");
    }
}

#[test]
fn les_cles_de_claude_code_sont_refusees_chacune_sur_sa_ligne() {
    let essai = Essai::neuf("claude");
    // Chacune à une valeur que `sorte = claude` accepte : c'est la sorte qui la refuse, non son domaine.
    let lignes = [
        "outils = WebSearch",
        r#"mcp = {"mcpServers":{}}"#,
        "api_relecteur = anthropic",
        "decoupeur = opus",
        "effort = high",
        "effort_relance = high",
        "effort_decoupeur = high",
        "effort_relecteur = high",
        "efforts_permis = low, high",
    ];
    for ligne in lignes {
        let cle = ligne.split(' ').next().unwrap();
        let (preuve, _) = essai.refuse(&format!("{}{ligne}\n", juste()), "6009 lancer.profil_ligne_refusee");
        let vu = format!("faux.profil:10 : « {cle} » : `{cle}` is a key of Claude Code, which");
        assert!(preuve.contains(&vu), "{preuve}");
    }
    let toutes = lignes.join("\n");
    let claude = format!("sorte = claude\napi = https://a.exemple.test\ncle = X\n{toutes}\n");
    essai.relire("claude", &claude);
}

#[test]
fn un_secret_ecrit_sur_une_ligne_refusee_ne_va_pas_sur_la_sortie_d_erreur() {
    let essai = Essai::neuf("secret");
    let secret = "sk-leurre-4f9a";
    let ligne_refusee = "6009 lancer.profil_ligne_refusee";
    let mcp = format!(r#"mcp = {{"mcpServers":{{"docs":{{"env":{{"CLE":"{secret}"}}}}}}}}"#);
    // Une clé connue, que la sorte refuse ou qui se redit, puis une clé mal écrite, et la clé collée seule.
    let cas = [
        (mcp, " : « mcp » : `mcp` is a key of Claude Code"),
        (format!("cle = {secret}"), " : « cle » : chaque clé s'écrit une fois"),
        (format!("clé = {secret}"), " : la clé est une de celles-ci : sorte, programme, modele"),
        (format!("{secret}=="), " : la clé est une de celles-ci : sorte, programme, modele"),
        (secret.to_string(), " : une ligne vaut « clé = valeur »"),
    ];
    for (ligne, dit) in cas {
        let (preuve, correction) = essai.refuse(&format!("{}{ligne}\n", juste()), ligne_refusee);
        assert!(preuve.contains(&format!("faux.profil:10{dit}")), "{ligne} : {preuve}");
        assert!(correction.contains("la ligne 10 "), "{ligne} : {correction}");
        assert!(!preuve.contains(secret) && !correction.contains(secret), "{ligne} : {preuve}\n{correction}");
    }
}

#[test]
fn lydite_plan_ne_dit_lire_que_pour_un_profil_claude_code() {
    // Il n'a pas de profil : un modèle que `rehearse` lit sous cette sorte y est refusé (`tests/porte.rs`).
    let aide = Essai::neuf("aide").lydite(&["plan", "--help"]);
    let aide = String::from_utf8_lossy(&aide.stdout).replace('\n', " ");
    assert!(aide.contains("as `lydite launch --plan` does under a `sorte = claude` profile"), "{aide}");
    let rangee = include_str!("../README.md").lines().find(|ligne| ligne.starts_with("| `lydite plan ")).unwrap();
    assert!(rangee.contains("as `launch` would under a `sorte = claude` profile"), "{rangee}");
}

#[test]
fn une_valeur_hors_de_ce_que_cette_sorte_permet_est_refusee_sur_sa_ligne() {
    let essai = Essai::neuf("valeurs");
    let ligne_refusee = "6009 lancer.profil_ligne_refusee";
    let cas = [
        ("sorte", "sorte = hermes", "la sorte d'une main est claude ou commande"),
        // Relatif, il désignerait un fichier du bac, que la main peut changer.
        ("conducteur", "conducteur = conducteur.py", "`conducteur` is the absolute path of the script"),
        ("conducteur", "conducteur = ~/conducteur.py", "`conducteur` is the absolute path of the script"),
        ("mur", "mur = exige", "runs only under `mur = natif`"),
        ("mur", "mur = demande", "runs only under `mur = natif`"),
        ("modele", "modele = grand modele", "a model name is written in [A-Za-z0-9._:/-]"),
        ("modele", "modele = modele[1m]", "a model name is written in [A-Za-z0-9._:/-]"),
        ("modele", "modele = modèle", "a model name is written in [A-Za-z0-9._:/-]"),
        ("modele", "modele = a@b", "a model name is written in [A-Za-z0-9._:/-]"),
        ("modele", "modele = a;b", "a model name is written in [A-Za-z0-9._:/-]"),
        ("modele", "modele = a$b", "a model name is written in [A-Za-z0-9._:/-]"),
        ("modele", r#"modele = a"b"#, "a model name is written in [A-Za-z0-9._:/-]"),
        ("modele", r"modele = a\b", "a model name is written in [A-Za-z0-9._:/-]"),
        ("prix", "prix = modele[1m] 1 2", "[A-Za-z0-9._:/-]"),
    ];
    for (cle, faute, regle) in cas {
        let (texte, ligne) = avec(cle, faute);
        let (preuve, _) = essai.refuse(&texte, ligne_refusee);
        assert!(preuve.contains(&format!("faux.profil:{ligne} : « {cle} » : ")) && preuve.contains(regle), "{preuve}");
    }
    // Les deux clés que le profil juste ne donne pas.
    for cle in ["relance", "relecteur"] {
        let faute = format!("{cle} = grand modele");
        let (preuve, _) = essai.refuse(&format!("{}{faute}\n", juste()), ligne_refusee);
        let vu = format!("faux.profil:10 : « {cle} » : a model name is written in [A-Za-z0-9._:/-]");
        assert!(preuve.contains(&vu), "{preuve}");
    }
    // Un prix nul à l'entrée et à la sortie, même si le cache a le sien : le plafond et le quota ne compteraient
    // presque rien. De même pour un modèle que seul un plan nommerait.
    for faute in [
        format!("prix = {MODELE} 0 0"),
        format!("prix = autre 1 2, {MODELE} 0.0 0.000000 1 1"),
        format!("prix = {MODELE} 1 2, autre 0 0"),
    ] {
        let (texte, ligne) = avec("prix", &faute);
        let (preuve, _) = essai.refuse(&texte, ligne_refusee);
        let vu = format!("faux.profil:{ligne} : « prix » : under `sorte = commande`, a model has a price: with 0");
        assert!(preuve.contains(&vu), "{preuve}");
    }
    // Un seul des deux passe : le plus petit prix qui s'écrive, de l'autre côté, compte déjà.
    for (nom, prix) in [("sortie", "0 0.000001"), ("entree", "0.000001 0")] {
        essai.relire(nom, &avec("prix", &format!("prix = {MODELE} {prix}")).0);
    }
    // L'hôte de `api`, redit dans `reseau` : la preuve l'aurait. Une autre casse ou le point de la racine, d'un côté
    // ou de l'autre, n'y change rien.
    let (ailleurs, _) = avec("api", "api = https://API.exemple.test./v1");
    for (profil, hote) in [
        (juste(), "api.exemple.test"),
        (juste(), "API.exemple.TEST"),
        (juste(), "api.exemple.test."),
        (ailleurs, "api.exemple.test"),
    ] {
        let faute = format!("reseau = docs.exemple.test, {hote}");
        let (preuve, _) = essai.refuse(&format!("{profil}{faute}\n"), ligne_refusee);
        assert!(preuve.contains("faux.profil:10 : « reseau » : the host of `api`"), "{preuve}");
    }
}

#[test]
fn une_adresse_ip_est_refusee_dans_api_comme_dans_reseau() {
    let essai = Essai::neuf("adresse");
    // Dans `api`, avec ou sans port, avec ou sans le point de la racine, et la machine elle-même avec elles. Le refus
    // ne reprend pas sa valeur.
    // Les autres formes qu'un résolveur lit comme une adresse : courte, en un nombre, en octal, en hexadécimal.
    let formes = ["192.7", "3221225991", "0300.0.2.7", "0xc0000207", "0XC0.0x0.0x2.0x7"];
    let entieres = ["192.0.2.7", "192.0.2.7:8443", "192.0.2.7.:8443", "localhost", "LocalHost:8443", "x.localhost"];
    for hote in entieres.into_iter().chain(formes).chain(["3221225991.:8443", "exemple.test.."]) {
        let (texte, ligne) = avec("api", &format!("api = https://{hote}/v1"));
        let (preuve, _) = essai.refuse(&texte, "6027 lancer.fournisseur");
        assert!(preuve.contains(&format!("faux.profil:{ligne} : « api » : ")), "{preuve}");
        assert!(preuve.contains("neither an IP address nor `localhost`") && !preuve.contains("https://"), "{preuve}");
        assert!(preuve.contains("that ends in `.localhost`") && preuve.contains("neither empty nor a number"));
    }
    for adresse in ["192.0.2.7", "192.0.2.7."].into_iter().chain(formes) {
        let faute = format!("reseau = docs.exemple.test, {adresse}");
        let (preuve, _) = essai.refuse(&format!("{}{faute}\n", juste()), "6009 lancer.profil_ligne_refusee");
        assert!(preuve.contains("faux.profil:10 : « reseau » : "), "{preuve}");
        assert!(preuve.contains("whose last part is not a number, not IP addresses"), "{preuve}");
    }
    // Un nom qui porte des nombres n'en est pas une.
    let (texte, _) = avec("api", "api = https://7.2.0.192.exemple.test/v1");
    essai.relire("nom", &format!("{texte}reseau = 192.exemple.test, 0x7f.exemple.test, exemple.t0, exemple.0xt\n"));
}

#[test]
fn sous_sorte_claude_les_memes_lignes_gardent_leur_reponse() {
    let essai = Essai::neuf("sous-claude");
    let fournisseur = "sorte = claude\napi = https://api.exemple.test/v1\ncle = LYDITE_ESSAI_CLE\n";
    let ligne_refusee = "6009 lancer.profil_ligne_refusee";
    // Un nom de modèle large, à chaque clé qui en prend un, avec les mots d'aujourd'hui.
    for cle in ["modele", "relance", "decoupeur", "relecteur"] {
        let (preuve, _) = essai.refuse(&format!("{fournisseur}{cle} = Vendeur/Modele\n"), ligne_refusee);
        let regle = "un modèle s'écrit en [a-z0-9.-] : un alias (sonnet, haiku, opus) ou un nom complet";
        assert!(preuve.contains(&format!("faux.profil:4 : « {cle} » : {regle}")), "{preuve}");
    }
    let (preuve, _) = essai.refuse(&format!("{fournisseur}prix = Vendeur/Modele 1 2\n"), ligne_refusee);
    assert!(preuve.contains("un prix s'écrit <modèle> <entrée> <sortie>") && preuve.contains("[a-z0-9.-]"), "{preuve}");
    // `conducteur` est la clé de l'autre sorte, écrite ou non.
    for sorte in ["sorte = claude\n", ""] {
        let texte = format!("{sorte}conducteur = {}\n", absolu("conducteur.py"));
        let (preuve, _) = essai.refuse(&texte, ligne_refusee);
        assert!(preuve.ends_with("`conducteur` goes only with `sorte = commande`"), "{preuve}");
    }
    // Une seconde ligne `sorte` reste celle qui est refusée, quelle que soit la sorte qu'elle dit.
    let deux = "sorte = claude\neffort = high\nsorte = commande\n";
    let (preuve, _) = essai.refuse(deux, ligne_refusee);
    assert!(preuve.ends_with("faux.profil:3 : « sorte » : chaque clé s'écrit une fois"), "{preuve}");
    // Ce que l'autre sorte refuse passe toujours : un prix nul, une adresse, l'hôte de `api` redit dans `reseau`, aucun
    // prix.
    essai.relire("gratuit", &format!("{fournisseur}prix = sonnet 0 0\n"));
    let adresse =
        "sorte = claude\napi = https://192.0.2.7/v1\ncle = LYDITE_ESSAI_CLE\nreseau = 192.0.2.7, 192.7, 0xc0000207\n";
    essai.relire("adresse", adresse);
    let rangees = essai.relire("redit", &format!("{fournisseur}reseau = api.exemple.test\n"));
    // Et ses défauts sont ceux d'avant : `sonnet` à la relance, l'effort de Claude Code, 20 dollars.
    for rangee in ["model: sonnet; retry: sonnet", "allowed efforts: any", "ceiling per hand: $20"] {
        assert!(rangees.iter().any(|vue| vue == rangee), "{rangee} : {rangees:?}");
    }
    assert!(!rangees.iter().any(|vue| vue.starts_with("kind: ")), "{rangees:?}");
}

/// Un profil `hermes` dont le conducteur est ce chemin.
fn hermes(essai: &Essai, conducteur: &std::path::Path) -> String {
    let texte = avec("conducteur", &format!("conducteur = {}", conducteur.display())).0;
    fs::write(essai.fichier("hermes"), &texte).unwrap();
    texte
}

#[test]
fn l_accord_couvre_le_contenu_du_conducteur() {
    let essai = Essai::neuf("conducteur");
    let conducteur = essai.racine.join("conducteur.py");
    let texte = hermes(&essai, &conducteur);
    let accord = essai.fichier("hermes").with_extension("conducteur.empreinte");
    // Le texte du profil et son empreinte, comme pour tout profil, puis une ligne sur le conducteur, qu'il rend.
    let accepter = || {
        let sortie = essai.lydite(&["accept", "hermes"]);
        assert_eq!(sortie.status.code(), Some(0), "{}", dit(&sortie));
        let empreinte = fs::read_to_string(essai.fichier("hermes").with_extension("empreinte")).unwrap();
        let sortie = String::from_utf8(sortie.stdout).unwrap();
        let du_conducteur = sortie.strip_prefix(&format!("{texte}fingerprint: {empreinte}\n"));
        let du_conducteur = du_conducteur.and_then(|reste| reste.strip_suffix('\n'));
        du_conducteur.unwrap_or_else(|| panic!("{sortie}")).to_string()
    };
    // Un refus du conducteur le nomme, et donne la commande, qui suffit.
    let lancer = |code: &str| {
        let sortie = essai.lydite(&["launch", "hermes", "objectif"]);
        let erreur = String::from_utf8_lossy(&sortie.stderr).into_owned();
        assert!(
            sortie.status.code() == Some(2) && erreur.starts_with(&format!("lydite : {code} ")),
            "{code} : {erreur}"
        );
        let nomme = erreur.contains(&format!("the conductor {}", conducteur.display()));
        let corrige = erreur.contains("lydite accept hermes") && !erreur.contains("6042");
        assert!(code == "6028" || nomme && corrige, "{erreur}");
        erreur
    };
    // Absent, il s'accepte, car une épreuve s'en passe, mais l'accord dit que rien ne se lancera, et rien ne se lance.
    let vu = accepter();
    assert!(vu.contains("cannot be read") && vu.contains("before you launch"), "{vu}");
    assert!(!accord.exists());
    let erreur = lancer("6011");
    assert!(erreur.contains("has no accepted fingerprint, and cannot be read: ") && erreur.contains("Put in place"));
    // Le profil accepté, mais pas son conducteur, comme avant qu'un accord le couvre : à accepter de nouveau.
    fs::write(&conducteur, "x").unwrap();
    let erreur = lancer("6011");
    assert!(!erreur.contains("cannot be read") && erreur.contains("fix: Read "), "{erreur}");
    // Le SHA-256 de `x`, écrit et montré. Le lancement passe alors à ce qui suit : le mur, qui n'est pas là.
    let empreinte = "2d711642b726b04401627ca9fbac32f5c8530fb1903cc4db02258717921a4881";
    assert_eq!(accepter(), format!("conductor fingerprint: {empreinte}"));
    assert_eq!(fs::read_to_string(&accord).unwrap(), empreinte);
    lancer("6028");
    // Changé d'un octet : les deux empreintes sont dites, chacune à sa place.
    fs::write(&conducteur, "y").unwrap();
    let autre = "a1fce4363854ff888cff4b8e7875d600c2682390412a8cf79b37d0b11148b0fa";
    let vues = format!("has changed: accepted fingerprint {empreinte}, fingerprint read {autre}");
    let erreur = lancer("6012");
    assert!(erreur.contains(&vues) && erreur.contains("fix: Read "), "{erreur}");
    // Accepté de nouveau, il passe. Tous ses octets comptent, au-delà des 4 Mio où Lydite coupe d'autres lectures, et
    // hors de l'UTF-8.
    let mut long = [&b"\xEF\xBB\xBF"[..], &vec![b'x'; 5 << 20], b"\xFF\r\n"].concat();
    fs::write(&conducteur, &long).unwrap();
    lancer("6012");
    let empreinte = "bad3b4ba7b32854c56208af7c95a227b4155937e1597db70ecd4d433aa367391";
    assert_eq!(accepter(), format!("conductor fingerprint: {empreinte}"));
    lancer("6028");
    long.pop();
    fs::write(&conducteur, &long).unwrap();
    lancer("6012");
    // Un accord vide n'en est pas un.
    fs::write(&accord, "").unwrap();
    lancer("6012");
    // Accepté, puis disparu un moment : le remettre suffit, et le refus le dit avant de parler d'un nouvel accord.
    fs::write(&conducteur, "x").unwrap();
    accepter();
    fs::remove_file(&conducteur).unwrap();
    let erreur = lancer("6012");
    assert!(erreur.contains("cannot be read") && erreur.contains("nothing is to be accepted again"), "{erreur}");
    fs::write(&conducteur, "x").unwrap();
    lancer("6028");
    // Un dossier à sa place n'est pas un script. Accepté ainsi, l'accord d'avant ne reste pas, et la ligne le dit.
    fs::remove_file(&conducteur).unwrap();
    fs::create_dir(&conducteur).unwrap();
    assert!(lancer("6012").contains("it is not a file"));
    let vu = accepter();
    assert!(vu.contains("it is not a file") && vu.contains("no earlier acceptance of it holds"), "{vu}");
    assert!(!accord.exists());
    // Un lien se suit : c'est le script au bout qui compte. Un fichier spécial n'en est pas un, et pourrait ne jamais
    // finir.
    #[cfg(unix)]
    {
        let lien = essai.racine.join("lien.py");
        fs::write(essai.racine.join("bout.py"), "x").unwrap();
        std::os::unix::fs::symlink("bout.py", &lien).unwrap();
        hermes(&essai, &lien);
        let sortie = essai.lydite(&["accept", "hermes"]);
        assert!(
            String::from_utf8_lossy(&sortie.stdout).contains("conductor fingerprint: 2d711642"),
            "{}",
            dit(&sortie)
        );
        hermes(&essai, std::path::Path::new("/dev/null"));
        let sortie = essai.lydite(&["accept", "hermes"]);
        assert!(String::from_utf8_lossy(&sortie.stdout).contains("/dev/null cannot be read (it is not a file)"));
    }
}

#[test]
fn un_accord_du_conducteur_qui_ne_s_ecrit_pas_n_accepte_rien() {
    let essai = Essai::neuf("accord-rate");
    let conducteur = essai.racine.join("conducteur.py");
    hermes(&essai, &conducteur);
    let accord = essai.fichier("hermes").with_extension("conducteur.empreinte");
    fs::create_dir(&accord).unwrap();
    // Un dossier tient la place de l'accord, qui ne s'efface donc pas, que le conducteur soit là ou non.
    for _ in 0..2 {
        let sortie = essai.lydite(&["accept", "hermes"]);
        let erreur = String::from_utf8_lossy(&sortie.stderr);
        assert!(sortie.status.code() == Some(2) && sortie.stdout.is_empty(), "{}", dit(&sortie));
        assert!(erreur.starts_with("lydite : 6006 "), "{erreur}");
        assert!(erreur.contains(&format!("erasing the fingerprint {}", accord.display())), "{erreur}");
        assert!(!essai.fichier("hermes").with_extension("empreinte").exists(), "le profil n'est pas accepté non plus");
        fs::write(&conducteur, "x").unwrap();
    }
    // De même si c'est l'empreinte du profil qui ne s'écrit pas : le script changé depuis l'accord n'est pas accepté,
    // et celui d'avant ne l'est plus.
    fs::remove_dir(&accord).unwrap();
    let accepter = || essai.lydite(&["accept", "hermes"]);
    assert_eq!(accepter().status.code(), Some(0));
    fs::write(&conducteur, "y").unwrap();
    let garde = essai.fichier("hermes").with_extension("empreinte");
    let empreinte = fs::read(&garde).unwrap();
    fs::remove_file(&garde).unwrap();
    fs::create_dir(&garde).unwrap();
    let sortie = accepter();
    assert!(sortie.status.code() == Some(2) && sortie.stdout.is_empty(), "{}", dit(&sortie));
    fs::remove_dir(&garde).unwrap();
    fs::write(&garde, empreinte).unwrap();
    let sortie = essai.lydite(&["launch", "hermes", "objectif"]);
    assert!(String::from_utf8_lossy(&sortie.stderr).starts_with("lydite : 6011 "), "{}", dit(&sortie));
}

#[test]
fn un_conducteur_range_a_cote_du_profil_n_est_pas_ecrase() {
    let essai = Essai::neuf("a-cote");
    let conducteur = essai.fichier("hermes").with_extension("conducteur");
    hermes(&essai, &conducteur);
    fs::write(&conducteur, "x").unwrap();
    let sortie = essai.lydite(&["accept", "hermes"]);
    assert_eq!(sortie.status.code(), Some(0), "{}", dit(&sortie));
    assert_eq!(fs::read_to_string(&conducteur).unwrap(), "x");
}

#[test]
fn un_accord_d_avant_reste_valable_pour_claude_code() {
    let essai = Essai::neuf("accord-d-avant");
    let identite = ["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"];
    let mut commit = Command::new("git");
    commit.args(identite).args(["commit", "-q", "--allow-empty", "-m", "c"]).current_dir(essai.racine.join("depot"));
    assert!(commit.status().unwrap().success());
    let texte = "sorte = claude\nmur = demande\n";
    // Son SHA-256, que `lydite accept` écrivait déjà avant que l'accord couvre un conducteur : une ligne, sans fin de
    // ligne.
    let empreinte = "afb51f6f274a84329cbabd630b37600cd0a73b2f742776f1f33ade82a926ef07";
    fs::write(essai.fichier("veille"), texte).unwrap();
    fs::write(essai.fichier("veille").with_extension("empreinte"), empreinte).unwrap();
    let profils = || {
        let entrees = fs::read_dir(essai.racine.join("lydite").join("profils")).unwrap();
        let mut noms: Vec<_> = entrees.map(|entree| entree.unwrap().file_name().into_string().unwrap()).collect();
        noms.sort();
        noms
    };
    // La main part : son programme n'existe pas, et c'est tout ce qui l'arrête.
    let lancer = || {
        let sortie = essai.lydite(&["launch", "veille", "objectif"]);
        assert_eq!(sortie.status.code(), Some(1), "{}", dit(&sortie));
        assert!(String::from_utf8_lossy(&sortie.stderr).contains("cannot start claude-absent"), "{}", dit(&sortie));
    };
    lancer();
    // Accepté de nouveau, il donne la même sortie et le même fichier, et aucun autre.
    let sortie = essai.lydite(&["accept", "veille"]);
    assert_eq!(String::from_utf8_lossy(&sortie.stdout), format!("{texte}fingerprint: {empreinte}\n"));
    assert_eq!(fs::read_to_string(essai.fichier("veille").with_extension("empreinte")).unwrap(), empreinte);
    assert_eq!(profils(), ["veille.empreinte", "veille.profil"]);
    lancer();
}

/// Le profil que le README donne à recopier, ses deux chemins absolus mis à ceux de ce système.
#[test]
fn le_profil_du_readme_s_accepte_tel_quel() {
    let readme = include_str!("../README.md");
    let (_, apres) = readme.split_once("A profile, `profils/hermes.profil`:").expect("la section de Hermes");
    let profil = apres.split("```").nth(1).unwrap().trim_start();
    let essai = Essai::neuf("readme");
    fs::create_dir_all(essai.racine.join("personnel")).unwrap();
    let conducteur = essai.racine.join("conducteur.py");
    fs::write(&conducteur, "x").unwrap();
    let texte = profil
        .replace("/path/to/conducteurs/hermes.py", &conducteur.display().to_string())
        .replace("/usr/bin/python3", &absolu("python"));
    let rangees = essai.relire("hermes", &texte);
    assert!(rangees.iter().any(|rangee| rangee.contains("provider.example")), "{rangees:?}");
}
