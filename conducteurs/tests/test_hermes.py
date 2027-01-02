"""Les essais du conducteur de Hermes, sans réseau et sans Hermes : une fausse bibliothèque note ce qu'elle reçoit.

Chaque essai lance le vrai script, comme Lydite le lancera : un programme, une ligne sur son entrée, une ligne sur sa
sortie. Le mur de Lydite est sous Linux seulement : ailleurs, ces essais se sautent.
"""

import hashlib
import json
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import threading
import unittest
from functools import partial
from importlib import util
from pathlib import Path
from unittest import mock

DOSSIER = Path(__file__).resolve().parents[1]
CONDUCTEUR = DOSSIER / "hermes.py"
# Isolé dès le premier Python : un `PYTHONPATH` ne charge rien du dossier de la tâche.
COMMANDE = [sys.executable, "-I", str(CONDUCTEUR)]
CLE = "cle-factice-du-conducteur-0123456789"
COMPTEURS = ("input", "output", "cache_read", "cache_write", "reasoning")
FINI = {
    "completed": True,
    "final_response": "C'est fait.\n\nPREUVE: vert",
    "turn_exit_reason": "text_response(finish_reason=stop)",
}


def jetons(entree=0, sortie=0, cache_lu=0, cache_ecrit=0, reflexion=0):
    return dict(zip(COMPTEURS, (entree, sortie, cache_lu, cache_ecrit, reflexion), strict=True))


# Une réponse comptée : Hermes prévient le conducteur avant chaque appel, et une main finie en a fait un.
UN_TOUR = [jetons(entree=1)]
COURTE = "the result cannot be formed: TypeError"


def une_main(**quoi):
    """Une main du script, chargé comme un module, avec un agent qui ne fait rien : ce qu'un essai de bout en bout
    attendrait une heure, ou verrait au hasard."""
    lieu = util.spec_from_file_location("conducteur_de_hermes", CONDUCTEUR)
    module = util.module_from_spec(lieu)
    lieu.loader.exec_module(module)
    main = module.Hand(None)
    main.agent, main.delay = mock.Mock(session_api_calls=0), 3600
    for nom, valeur in quoi.items():
        setattr(main, nom, valeur)
    return main


@unittest.skipUnless(sys.platform.startswith("linux"), "Lydite's wall is Linux only")
class Conducteur(unittest.TestCase):
    def setUp(self):
        racine = tempfile.TemporaryDirectory(ignore_cleanup_errors=True)
        self.addCleanup(racine.cleanup)
        # Un chemin sans lien : Hermes nomme son installation par le chemin résolu de son code.
        self.racine = Path(racine.name).resolve()
        self.maison, self.bac, self.tmp = (self.racine / nom for nom in ("maison", "bac", "tmp"))
        self.bac.mkdir()
        self.tmp.mkdir()
        self.hermes = self.maison / ".hermes"
        self.code = self.hermes / "hermes-agent"
        shutil.copytree(DOSSIER / "tests" / "faux", self.code)
        (self.code / "pyproject.toml").write_text('[project]\nversion = "1.0.6"\n', encoding="utf-8")
        self.scenario(tours=[jetons(entree=1000)], fin=FINI)
        self.installer(self.code)

    def installer(self, code, nom="venv"):
        """Une installation comme celle de Hermes : `installs/<empreinte du chemin du code>/facts.json`, et son
        environnement, où `bin/python` est un lien, comme dans tout environnement de Python."""
        etat = self.hermes / "installs" / hashlib.sha256(str(code).encode()).hexdigest()[:16]
        self.environnement, self.faits = etat / nom, etat / "facts.json"
        (self.environnement / "bin").mkdir(parents=True)
        (self.environnement / "bin" / "python").symlink_to(sys.executable)
        base = Path(sys._base_executable).parent
        (self.environnement / "pyvenv.cfg").write_text(f"home = {base}\n", encoding="utf-8")
        faits = {"packages": {"venv": {"environment": str(self.environnement)}}, "schema": 1}
        self.faits.write_text(json.dumps(faits), encoding="utf-8")

    def scenario(self, **quoi):
        (self.code / "scenario.json").write_text(json.dumps(quoi), encoding="utf-8")

    def vu(self):
        return json.loads((self.code / "vu.json").read_text(encoding="utf-8"))

    def demande(self, **autres):
        prix = {"entree": 1, "sortie": 10, "cache_lu": 0.1, "cache_ecrit": 2}
        base = {"consigne": "Corrige.", "modele": "m", "api": "https://un.example/v1", "cle": CLE, "prix": prix}
        return base | {"plafond": 1, "delai": 3600} | autres

    def lancer(self, demande=None, *drapeaux, env=None, code=None, par=()):
        """Lance le conducteur ; rend sa ligne, lue. Une seule ligne sort, et le code dit si la main a fini."""
        entree = demande if isinstance(demande, str) else json.dumps(demande or self.demande()) + "\n"
        (self.code / "vu.json").unlink(missing_ok=True)
        rendu = subprocess.run(
            [*par, *COMMANDE, *drapeaux],
            input=entree,
            capture_output=True,
            encoding="utf-8",
            timeout=30,
            check=False,
            cwd=self.bac,
            env={"PATH": os.environ["PATH"], "HOME": str(self.maison), "TMPDIR": str(self.tmp)} | (env or {}),
        )
        self.erreurs = rendu.stderr
        self.sortie = rendu.stdout
        self.assertEqual(rendu.stdout.count("\n"), 1, rendu.stdout + rendu.stderr)
        # Lydite refuse la ligne entière pour un NaN, ou pour la moitié d'un couple d'Unicode.
        ligne = json.loads(rendu.stdout, parse_constant=self.fail)
        json.dumps(ligne, ensure_ascii=False).encode()
        self.assertEqual(ligne["type"], "result")
        self.assertEqual(ligne["is_error"], ligne["subtype"] != "success")
        self.assertEqual(rendu.returncode, 1 if ligne["is_error"] else 0, rendu.stderr)
        self.assertIs(type(ligne["duration_ms"]), int)
        if code is not None:
            self.assertEqual(rendu.returncode, code, ligne)
        return ligne

    # Ce que Lydite lit.

    def test_l_echange_d_exemple_est_celui_du_script(self):
        echange = json.loads((DOSSIER / "exchange.json").read_text(encoding="utf-8"))
        attendu = echange["result"]
        self.scenario(
            tours=[
                jetons(entree=2000, sortie=1000, cache_ecrit=2500, reflexion=400),
                jetons(entree=1000, sortie=500, cache_lu=100_000),
            ],
            fin=FINI | {"final_response": attendu["result"]},
        )
        ligne = self.lancer(echange["request"])
        self.assertTrue(0 < ligne["duration_ms"] < 30_000, "la durée est en millisecondes")
        ligne["duration_ms"] = attendu["duration_ms"]
        for lieu, cout in ((ligne, "total_cost_usd"), (ligne["modelUsage"]["Vendor/Model-1"], "costUSD")):
            self.assertAlmostEqual(lieu[cout], attendu["total_cost_usd"], places=9)
            lieu[cout] = attendu["total_cost_usd"]
        self.assertEqual(ligne, attendu)

    def test_la_reponse_arrive_au_signe_pres(self):
        # Lydite lit la dernière ligne ; un séparateur de lignes d'Unicode ne coupe pas la ligne JSON.
        # Longue, elle remplit plus d'un tuyau ; ses blancs du bord restent.
        texte = "  Une réponse\u2028avec « des signes »" + " et longue" * 20_000 + "\n\nIMPOSSIBLE: rien à changer\n"
        self.scenario(tours=[jetons(entree=1)], fin=FINI | {"final_response": texte})
        self.assertEqual(self.lancer(code=0)["result"], texte)
        self.assertEqual(len(self.sortie.splitlines()), 1)

    def test_le_cout_est_celui_des_jetons_ecrits_meme_si_hermes_compte_encore(self):
        # Plus de dollars que n'en valent ses jetons, et Lydite compte à la main son plafond entier.
        self.scenario(tours=[jetons(entree=1000)], fin=FINI, casse="compte en route")
        ligne = self.lancer(code=0)
        self.assertGreaterEqual(ligne["usage"]["input_tokens"], 1000)
        self.assertEqual(ligne["modelUsage"]["m"]["inputTokens"], ligne["usage"]["input_tokens"])
        for cout in (ligne["total_cost_usd"], ligne["modelUsage"]["m"]["costUSD"]):
            self.assertAlmostEqual(cout, ligne["usage"]["input_tokens"] / 1e6, places=12)

    def test_chaque_sorte_de_jetons_se_compte_une_fois_a_son_prix(self):
        self.scenario(tours=[jetons(entree=100_000), jetons(sortie=20_000, reflexion=5_000)], fin=FINI)
        self.assertAlmostEqual(self.lancer()["total_cost_usd"], 0.1 + 0.2)
        self.scenario(tours=[jetons(cache_lu=1_000_000)], fin=FINI)
        ligne = self.lancer()
        self.assertAlmostEqual(ligne["total_cost_usd"], 0.1)
        self.assertEqual(ligne["usage"]["input_tokens"], 0)
        self.assertEqual(ligne["usage"]["cache_read_input_tokens"], 1_000_000)
        self.scenario(tours=[jetons(cache_ecrit=100_000)], fin=FINI)
        ligne = self.lancer()
        self.assertAlmostEqual(ligne["total_cost_usd"], 0.2)
        self.assertEqual(ligne["usage"]["cache_creation_input_tokens"], 100_000)

    def test_un_cache_sans_prix_vaut_l_entree(self):
        self.scenario(tours=[jetons(cache_lu=100_000), jetons(cache_ecrit=100_000)], fin=FINI)
        ligne = self.lancer(self.demande(prix={"entree": 3, "sortie": 10}))
        self.assertAlmostEqual(ligne["total_cost_usd"], 0.6)
        # Un cache gratuit n'est pas un cache sans prix.
        ligne = self.lancer(self.demande(prix={"entree": 3, "sortie": 10, "cache_lu": 0, "cache_ecrit": 0}))
        self.assertEqual(ligne["total_cost_usd"], 0)

    def test_la_demande_se_lit_entiere(self):
        # Plus longue qu'un tuyau, en UTF-8, et sans fin de ligne.
        consigne = "Répare « ça »." + " Et encore." * 20_000
        self.lancer(json.dumps(self.demande(consigne=consigne), ensure_ascii=False), code=0)
        self.assertEqual(self.vu()["consigne"], consigne)

    # Les arrêts.

    def test_le_plafond_arrete_avant_l_appel_suivant(self):
        # 0,3 $ par tour : le plafond de 1 $ est passé après le quatrième, et le cinquième ne part pas.
        self.scenario(tours=[jetons(sortie=30_000)] * 9, fin=FINI)
        ligne = self.lancer(code=1)
        self.assertEqual(self.vu()["appels"], 4)
        self.assertEqual(ligne["subtype"], "error_max_budget_usd")
        self.assertEqual(ligne["num_turns"], 4)
        self.assertIn("cap of $1", ligne["result"])
        self.assertAlmostEqual(ligne["total_cost_usd"], 1.2)
        self.assertIsNone(ligne["api_error_status"])
        self.assertNotIn("rappel_leve", self.vu())
        self.assertTrue(self.vu()["ferme"])
        # Hermes tombe en s'arrêtant : c'est encore le plafond, que Lydite ne relance pas.
        self.scenario(tours=[jetons(sortie=30_000)] * 9, fin=FINI, casse="arrêt")
        self.assertEqual(self.lancer(code=1)["subtype"], "error_max_budget_usd")

    def test_le_plafond_arrete_avant_une_reprise_dans_le_meme_tour(self):
        # Hermes redemande une réponse coupée sans rappeler le conducteur : 0,3 $ par appel, et le cinquième ne part
        # pas, que le plafond soit passé au premier tour ou au second, avec ou sans flux.
        reprises = [jetons(sortie=30_000)] * 5
        for tours in ([reprises], [reprises[:3], reprises], [jetons(sortie=30_000), reprises]):
            for sans_flux in (False, True):
                with self.subTest(tours=[len(tour) for tour in tours], sans_flux=sans_flux):
                    self.scenario(tours=tours, fin=FINI, sans_flux=sans_flux)
                    ligne = self.lancer(code=1)
                    self.assertEqual((ligne["subtype"], self.vu()["appels"]), ("error_max_budget_usd", 4))
                    self.assertAlmostEqual(ligne["total_cost_usd"], 1.2)
                    self.assertTrue(self.vu()["interrompu"])
        # Sous le plafond, les reprises se font, et la main finit.
        self.scenario(tours=[reprises[:3]], fin=FINI)
        self.assertEqual(self.lancer(code=0)["num_turns"], 3)

    def test_une_reprise_apres_une_reponse_sans_jetons_ne_part_pas(self):
        # La reprise, comptée, cacherait au tour suivant que la première ne l'a pas été.
        self.scenario(tours=[[jetons(), jetons(sortie=100)], jetons(sortie=100)], fin=FINI)
        ligne = self.lancer(code=1)
        self.assertEqual((ligne["subtype"], self.vu()["appels"]), ("error_during_execution", 1))
        self.assertIn("without saying how many tokens", ligne["result"])

    def test_un_arret_deja_pose_retient_l_appel_suivant(self):
        # L'heure a passé pendant le tour, et rien d'autre n'arrête la main : sans flux, Hermes ne regarderait pas son
        # propre arrêt avant d'appeler.
        main, appel = une_main(cap=1), mock.Mock()
        main.judge = lambda _: None
        main.time_is_up()
        with self.assertRaises(InterruptedError):
            main.checked(appel)()
        appel.assert_not_called()

    def test_un_appel_que_hermes_compte_deux_fois_n_est_pas_un_detour(self):
        # Hermes renvoie de lui-même une demande que la connexion a cassée, et peut compter les deux réponses.
        main = une_main(cap=1)
        main.judge = lambda _: None
        for tour in range(1, 4):
            main.before_turn(tour)
            main.checked(lambda: None)()
            main.agent.session_api_calls += 2
        self.assertFalse(main.unheld())
        self.assertIsNone(main.stop)

    def test_un_appel_qui_evite_le_conducteur_se_dit_et_arrete(self):
        # Une autre version de Hermes pourrait garder ces méthodes et ne plus passer par elles.
        self.scenario(tours=[jetons(sortie=100)] * 9, fin=FINI, casse="détour")
        ligne = self.lancer(code=1)
        self.assertEqual((ligne["subtype"], self.vu()["appels"]), ("error_during_execution", 1))
        self.assertIn("its cap may not have held", ligne["result"])
        # Le dernier appel d'une main finie se voit aussi, et le compte reste.
        for tours, casse in (([jetons(sortie=100)], "détour"), ([jetons(sortie=50)] * 2, "détour ensuite")):
            with self.subTest(casse=casse):
                self.scenario(tours=tours, fin=FINI, casse=casse)
                ligne = self.lancer(code=1)
                self.assertIn("its cap may not have held", ligne["result"])
                self.assertEqual(ligne["usage"]["output_tokens"], 100)
        # Sans l'une d'elles, ou si elle ne s'appelle pas, l'agent ne part pas, et `--check` le dit.
        for casse in ("méthode", "méthode nulle"):
            self.scenario(tours=[jetons(sortie=100)], fin=FINI, casse=casse)
            for drapeaux in ([], ["--check"]):
                with self.subTest(casse=casse, drapeaux=drapeaux):
                    ligne = self.lancer(None, *drapeaux, code=1)
                    self.assertIn("Hermes does not start", ligne["result"])
                    self.assertIn("_interruptible_api_call", ligne["result"])
                    self.assertNotIn("consigne", self.vu())

    def test_le_plafond_compte_chaque_sorte_de_jetons(self):
        # 0,6 $ par tour, par une seule sorte de jetons : le plafond de 1 $ est passé après le deuxième.
        sortes = {"entree": 600_000, "sortie": 60_000, "cache_lu": 6_000_000, "cache_ecrit": 300_000}
        for sorte, nombre in sortes.items():
            with self.subTest(sorte=sorte):
                self.scenario(tours=[jetons(**{sorte: nombre})] * 9, fin=FINI)
                self.assertEqual(self.lancer()["subtype"], "error_max_budget_usd")
                self.assertEqual(self.vu()["appels"], 2)

    def test_aucune_main_ne_part_sans_frein(self):
        # Hermes avale ce que le rappel lève. Un plafond qui ne se compare pas, ou un compte perdu en route, arrête donc
        # la main d'une autre façon : une demande refusée, ou au plus les quatre appels du plafond.
        sans = self.demande()
        del sans["plafond"]
        infini = float("inf")
        demandes = [sans] + [self.demande(plafond=p) for p in (None, "beaucoup", float("nan"), infini, "inf", -1)]
        prix = self.demande()["prix"]
        demandes += [self.demande(prix=prix | {nom: faux}) for nom in prix for faux in (-1, infini, float("nan"))]
        self.scenario(tours=[jetons(sortie=30_000)] * 9, fin=FINI)
        for demande in demandes:
            with self.subTest(plafond=demande.get("plafond", "absent"), prix=demande["prix"]):
                self.assertIn("the request cannot be read", self.lancer(demande, code=1)["result"])
                self.assertFalse((self.code / "vu.json").exists())
        # Un plafond en texte se lit, et arrête au même appel ; un plafond nul arrête avant le premier.
        for plafond, appels in (("1", 4), (0, 0)):
            with self.subTest(plafond=plafond):
                ligne = self.lancer(self.demande(plafond=plafond), code=1)
                self.assertEqual((ligne["subtype"], self.vu()["appels"]), ("error_max_budget_usd", appels))
        self.scenario(tours=[jetons(sortie=30_000)] * 9, fin=FINI, perdu="session_output_tokens")
        self.lancer(code=1)
        self.assertEqual(self.vu()["appels"], 1)

    def test_le_plafond_atteint_au_signe_pres_arrete(self):
        self.scenario(tours=[jetons(entree=1_000_000)] * 3, fin=FINI)
        self.assertEqual(self.lancer()["subtype"], "error_max_budget_usd")
        self.assertEqual(self.vu()["appels"], 1)

    def test_une_main_qui_finit_sous_son_plafond_ou_sur_son_dernier_appel_a_fini(self):
        self.scenario(tours=[jetons(sortie=30_000)] * 3, fin=FINI)
        self.lancer(code=0)
        self.scenario(tours=[jetons(sortie=90_000), jetons(sortie=90_000)], fin=FINI)
        self.assertAlmostEqual(self.lancer(code=0)["total_cost_usd"], 1.8)

    def test_une_main_ratee_au_dela_de_son_plafond_ne_repart_pas(self):
        # Ratée sur ce dernier appel, tombée, ou en panne : Lydite relancerait une erreur ordinaire, et le plafond
        # avec. Ce qui l'a fait rater se dit encore.
        panne = {"failed": True, "error": "HTTP 429: plus tard", "failure_reason": "rate_limit"}
        for fin, casse, dit in (
            ({"failed": True, "error": "raté"}, None, "raté"),
            (panne, None, "plus tard"),
            (FINI, "en route", "Hermes tombe"),
            ({"completed": True, "turn_exit_reason": "empty_response_exhausted"}, None, "empty_response"),
        ):
            with self.subTest(dit=dit):
                self.scenario(tours=[jetons(sortie=90_000)] * 2, fin=fin, casse=casse)
                ligne = self.lancer(code=1)
                self.assertEqual((ligne["subtype"], ligne["is_error"]), ("error_max_budget_usd", True))
                self.assertIn("reached its cap of $1, then failed", ligne["result"])
                self.assertIn(dit, ligne["result"])
        # Sous son plafond, elle a raté, et c'est tout.
        self.scenario(tours=[jetons(sortie=90_000)], fin={"failed": True, "error": "raté"})
        ligne = self.lancer(code=1)
        self.assertEqual((ligne["subtype"], ligne["result"]), ("error_during_execution", "raté"))

    def test_l_appel_compte_apres_l_arret_a_l_heure_peut_atteindre_le_plafond(self):
        self.scenario(tours=[jetons(entree=1000)], fin=FINI, casse="compte après l'arrêt")
        ligne = self.lancer(self.demande(delai=3), code=1)
        self.assertEqual(ligne["subtype"], "error_max_budget_usd")
        self.assertIn("before its time was up", ligne["result"])

    def test_un_compte_perdu_apres_l_arret_au_plafond_n_en_change_pas_la_raison(self):
        main = une_main(cap=1)
        main.judge = lambda _: ("error_max_budget_usd", "le plafond", None)
        main.before_turn(2)
        main.judge = lambda _: ("error_during_execution", "illisible", None)
        main.before_turn(3)
        main.time_is_up()
        self.assertEqual(main.stop[1], "le plafond")

    def test_l_arret_que_l_heure_pose_pendant_un_jugement_reste(self):
        # Sans lui, rien n'écrirait la ligne d'une main que Hermes ne rend pas.
        main = une_main(cap=1)

        def juger(_):
            main.judge = lambda _: None
            main.time_is_up()

        main.judge = juger
        main.before_turn(2)
        self.assertIn("before its time was up", main.stop[1])

    def test_l_arret_que_le_plafond_pose_pendant_que_l_heure_juge_reste(self):
        # L'ordre inverse : la main est au plafond, et Lydite ne doit pas la relancer.
        main = une_main(cap=1)

        def juger(_):
            main.judge = lambda _: ("error_max_budget_usd", "le plafond", None)
            main.before_turn(2)

        main.judge = juger
        main.time_is_up()
        self.assertEqual(main.stop[:2], ("error_max_budget_usd", "le plafond"))

    def test_les_deux_minuteurs_d_une_main_d_une_heure(self):
        # Une minute avant la fin, puis une demie : les autres essais, courts, ne voient que le dixième.
        for delai, attendus in ((3600, (3540, 3570)), (600, (540, 570)), (300, (270, 285))):
            with self.subTest(delai=delai), mock.patch("threading.Timer") as minuteur:
                une_main(delay=delai).watch_the_time()
                attentes = [appel.args[0] for appel in minuteur.call_args_list]
                for attente, attendu in zip(attentes, attendus, strict=True):
                    self.assertAlmostEqual(attente, attendu, delta=5)

    def test_un_delai_absent_ou_faux_se_refuse_et_un_delai_nul_arrete_avant_tout_appel(self):
        sans = self.demande()
        del sans["delai"]
        for demande in (sans, *(self.demande(delai=faux) for faux in (None, "tard", -1, float("inf")))):
            with self.subTest(delai=demande.get("delai", "absent")):
                self.assertIn("the request cannot be read", self.lancer(demande, code=1)["result"])
                self.assertFalse((self.code / "vu.json").exists())
        ligne = self.lancer(self.demande(delai=0), code=1)
        self.assertIn("before its time was up (0 s)", ligne["result"])
        self.assertEqual(ligne["usage"]["input_tokens"], 0)

    def test_trop_de_tours_se_dit_et_arrete_avant_le_suivant(self):
        self.scenario(tours=[jetons(entree=1)] * 205, fin=FINI)
        ligne = self.lancer(code=1)
        self.assertEqual((ligne["subtype"], self.vu()["appels"]), ("error_max_turns", 200))
        self.assertIn("200 turns", ligne["result"])

    def test_le_delai_arrete_hermes_avant_que_lydite_ne_tue_la_main(self):
        # Hermes obéit, ou non : la ligne part avant la fin du délai, avec ce qu'il a compté, et une seule fois.
        for casse in ("lente", "sourde"):
            self.scenario(tours=[jetons(entree=1000)], fin=FINI, casse=casse)
            ligne = self.lancer(self.demande(delai=3), code=1)
            self.assertEqual(ligne["subtype"], "error_during_execution", casse)
            self.assertIn("before its time was up (3 s)", ligne["result"])
            self.assertEqual(ligne["usage"]["input_tokens"], 1000, casse)
            self.assertTrue(2500 < ligne["duration_ms"] < 3000, f"{casse} : {ligne['duration_ms']} ms")
            self.assertEqual("ferme" in self.vu(), casse == "lente", "celui qui obéit se ferme")

    def test_le_plafond_atteint_se_dit_meme_si_le_temps_passe_ensuite(self):
        # Hermes n'obéit pas à l'arrêt du plafond, ou sa dernière réponse l'a passé sans autre tour ; l'heure vient :
        # une tâche au plafond ne repart pas.
        for tours in ([jetons(entree=2_000_000), jetons(entree=1)], [jetons(entree=2_000_000)]):
            self.scenario(tours=tours, fin=FINI, casse="sourde")
            ligne = self.lancer(self.demande(delai=3), code=1)
            self.assertEqual(ligne["subtype"], "error_max_budget_usd")

    def test_une_main_qui_finit_a_l_heure_de_son_arret_a_fini(self):
        self.scenario(tours=[jetons(entree=1000)], fin=FINI, casse="finie à l'arrêt")
        self.assertEqual(self.lancer(self.demande(delai=3), code=0)["result"], FINI["final_response"])
        # De même si sa dernière réponse a passé le plafond : sans l'heure, elle aurait fini aussi.
        self.scenario(tours=[jetons(entree=2_000_000)], fin=FINI, casse="finie à l'arrêt")
        self.assertEqual(self.lancer(self.demande(delai=3), code=0)["result"], FINI["final_response"])

    def test_une_main_arretee_avant_un_tour_n_a_pas_fini_quoi_que_hermes_en_dise(self):
        for tours, subtype, dit in (
            ([jetons(entree=2_000_000), jetons(entree=1)], "error_max_budget_usd", "cap of $1"),
            ([jetons(entree=1)] * 205, "error_max_turns", "200 turns"),
            ([jetons()] * 2, "error_during_execution", "without saying how many tokens"),
        ):
            with self.subTest(dit=dit):
                self.scenario(tours=tours, fin=FINI, casse="finie à l'arrêt")
                ligne = self.lancer(code=1)
                self.assertEqual(ligne["subtype"], subtype)
                self.assertIn(dit, ligne["result"])
        # L'heure passe après cet arrêt-là, ou avant lui : c'est encore le plafond.
        for tours, casse in (
            ([jetons(entree=2_000_000), jetons(entree=1)], "finie au second arrêt"),
            ([jetons(entree=2_000_000)], "rappel après l'arrêt"),
        ):
            with self.subTest(casse=casse):
                self.scenario(tours=tours, fin=FINI, casse=casse)
                self.assertEqual(self.lancer(self.demande(delai=3), code=1)["subtype"], "error_max_budget_usd")

    def test_le_plafond_ne_se_perd_pas_dans_une_fin_sans_reponse(self):
        # À l'heure, le plafond est atteint ; puis Hermes dit `completed` d'un modèle qui n'a rien répondu. Une panne du
        # fournisseur ferait repartir la tâche.
        fin = {"completed": True, "turn_exit_reason": "empty_response_exhausted", "failure_reason": "rate_limit"}
        self.scenario(tours=[jetons(entree=2_000_000)], fin=fin, casse="finie à l'arrêt")
        ligne = self.lancer(self.demande(delai=3), code=1)
        self.assertEqual((ligne["subtype"], ligne["api_error_status"]), ("error_max_budget_usd", None))

    def test_une_heure_lue_trop_tard_rend_quand_meme_une_ligne(self):
        # Le compte se lit encore quand l'heure d'écrire sans Hermes est passée.
        self.scenario(tours=[jetons(entree=1000)], fin=FINI, casse="sourde et lente à compter")
        ligne = self.lancer(self.demande(delai=3), code=1)
        self.assertIn("before its time was up", ligne["result"])
        self.assertEqual(ligne["usage"]["input_tokens"], 1000)

    def test_un_agent_qui_ne_finit_pas_de_se_former_se_dit_avant_l_heure(self):
        self.scenario(casse="formation sans fin")
        for drapeaux in ([], ["--check"]):
            ligne = self.lancer(self.demande(delai=3), *drapeaux, code=1)
            self.assertIn("before its time was up", ligne["result"])
            self.assertEqual(ligne["usage"]["input_tokens"], 0)

    def test_un_fournisseur_qui_ne_dit_pas_ses_jetons_arrete_la_main(self):
        # Hermes compte l'appel et aucun jeton : sans cet arrêt, la main n'aurait ni plafond ni compte.
        self.scenario(tours=[jetons()] * 9, fin=FINI)
        ligne = self.lancer(code=1)
        self.assertEqual((ligne["subtype"], self.vu()["appels"]), ("error_during_execution", 1))
        self.assertIn("without saying how many tokens", ligne["result"])
        depense = {"usage", "modelUsage", "total_cost_usd", "num_turns"}
        self.assertFalse(depense & set(ligne))
        # De même s'il se tait en route : ce qui a été compté avant n'est pas toute la dépense.
        self.scenario(tours=[jetons(sortie=100)] * 2 + [jetons()] * 9, fin=FINI)
        ligne = self.lancer(code=1)
        self.assertEqual((ligne["subtype"], self.vu()["appels"]), ("error_during_execution", 3))
        self.assertIn("without saying how many tokens", ligne["result"])
        self.assertFalse(depense & set(ligne))
        # Muet sur sa dernière réponse seulement, la main a fini, et son compte ne se dit pas.
        self.scenario(tours=[jetons(sortie=100), jetons()], fin=FINI)
        self.assertFalse(depense & set(self.lancer(code=0)))

    def test_une_main_que_rien_n_a_freinee_n_a_pas_fini(self):
        # Une autre version de Hermes pourrait accepter le rappel et ne plus l'appeler : les appels tiennent le plafond.
        self.scenario(tours=[jetons(sortie=30_000)] * 9, fin=FINI, casse="rappel")
        ligne = self.lancer(code=1)
        self.assertEqual((ligne["subtype"], self.vu()["appels"]), ("error_max_budget_usd", 4))
        # Ni l'un ni les autres, ou le seul premier appel : elle a passé son plafond, et ne repart pas.
        for casse in ("rappel et détour", "rappel et détour ensuite"):
            with self.subTest(casse=casse):
                self.scenario(tours=[jetons(sortie=30_000)] * 9, fin=FINI, casse=casse)
                ligne = self.lancer(code=1)
                self.assertEqual(ligne["subtype"], "error_max_budget_usd")
                self.assertIn("its cap may not have held", ligne["result"])
                self.assertAlmostEqual(ligne["total_cost_usd"], 2.7)
        # Sous son plafond, rien ne l'a arrêtée à 200 tours : sans le rappel, elle n'a pas fini non plus.
        self.scenario(tours=[jetons(entree=1)] * 205, fin=FINI, casse="rappel")
        ligne = self.lancer(code=1)
        self.assertIn("its cap may not have held", ligne["result"])
        self.assertEqual(ligne["usage"]["input_tokens"], 205)
        # Même si Hermes ne compte plus ses réponses : aucun appel n'est venu, et ce zéro n'est pas sa dépense.
        for quoi in ({"tours": []}, {"tours": [jetons(sortie=100)] * 2, "casse": "détour non compté"}):
            with self.subTest(quoi=quoi):
                self.scenario(fin=FINI, **quoi)
                ligne = self.lancer(code=1)
                self.assertIn("its cap may not have held", ligne["result"])
                self.assertFalse({"usage", "modelUsage", "total_cost_usd", "num_turns"} & set(ligne))

    # Fini, ou raté.

    def test_rien_de_ce_qui_n_est_pas_fini_ne_passe_pour_fini(self):
        # La raison d'une fin ordinaire, que chaque cas change s'il en a une autre : chaque contrôle se voit seul.
        texte = {"final_response": "Presque.\n\nPREUVE: vert", "turn_exit_reason": FINI["turn_exit_reason"]}
        for fin in (
            {"failed": True, "completed": True},
            {"failed": True, "error": "HTTP 403: refusé", "failure_reason": "auth"},
            {"completed": False},
            {"interrupted": True, "completed": True},
            {"interrupted": True},
            # Hermes dit aussi `completed` de ces fins-là.
            {"completed": True, "turn_exit_reason": "empty_response_exhausted", "failure_reason": "empty_response"},
            {"completed": True, "turn_exit_reason": "local_processing_error(x)", "failure_reason": "loop_error"},
            {"completed": True, "turn_exit_reason": "partial_stream_recovery"},
            # La fin d'une autre version de Hermes, qui ne dirait pas sa raison.
            {"completed": True, "turn_exit_reason": None},
        ):
            with self.subTest(fin=fin):
                self.scenario(tours=[jetons(entree=1000)], fin=texte | fin)
                ligne = self.lancer(code=1)
                self.assertEqual(ligne["subtype"], "error_during_execution")
                self.assertIsNone(ligne["api_error_status"])
                self.assertIn(fin.get("error", "Presque."), ligne["result"])
                if "error" not in fin:
                    raison = (texte | fin)["turn_exit_reason"] or "no end reason"
                    self.assertTrue(ligne["result"].startswith(raison), ligne["result"])
                self.assertEqual(ligne["usage"]["input_tokens"], 1000)

    def test_une_panne_du_fournisseur_se_distingue_d_une_erreur(self):
        attendus = {
            "rate_limit": 429,
            "upstream_rate_limit": 429,
            "server_error": 500,
            "overloaded": 503,
            # Un hôte que le mur refuse finit en `timeout` : ce n'est pas une panne à attendre.
            "timeout": None,
            # Hermes en a une pour un 401 et un 403 : seul son texte dit lequel (l'essai suivant).
            "auth": None,
            "billing": None,
            "context_overflow": None,
            "une raison neuve": None,
        }
        for raison, statut in attendus.items():
            with self.subTest(raison=raison):
                fin = {"failed": True, "error": "raté", "failure_reason": raison, "final_response": "raté"}
                self.scenario(tours=UN_TOUR, fin=fin)
                ligne = self.lancer(code=1)
                self.assertEqual(ligne["api_error_status"], statut)
                self.assertEqual(ligne["result"], "raté")
                self.assertEqual(self.vu()["menees"], 1, "c'est Lydite qui relance, et non le conducteur")

    def test_une_cle_refusee_se_dit_401(self):
        # Lydite ne lance alors aucune autre main avec elle (7025). Un 403 peut venir d'ailleurs que de la clé.
        for erreur, raison, statut in (
            ("HTTP 401: Invalid API key", "auth", 401),
            ("HTTP 403: region", "auth", None),
            ("la clé HTTP 401", "auth", None),
            ("HTTP 401: Invalid API key", "timeout", None),
        ):
            with self.subTest(erreur=erreur, raison=raison):
                self.scenario(tours=[], fin={"failed": True, "error": erreur, "failure_reason": raison})
                self.assertEqual(self.lancer(code=1)["api_error_status"], statut)

    def test_la_ligne_se_lit_quoi_que_le_fournisseur_reponde(self):
        # Une moitié de caractère : Python l'écrit, et Lydite refuse alors la ligne entière.
        self.scenario(tours=[], fin={"failed": True, "error": "raté \ud83d ici"})
        self.assertEqual(self.lancer(code=1)["result"], "raté ? ici")

    def test_une_reponse_sans_fin_se_coupe_et_garde_sa_derniere_ligne(self):
        # Au-delà de 4 Mio, Lydite perdrait la ligne, et une main finie avec elle. Chaque signe de la première réponse
        # en prend douze une fois écrit.
        fin = "\nPREUVE: vert"
        for reponse in ("\U0001f600" * 1_000_000 + fin, "a" * 5_000_000 + fin):
            self.scenario(tours=UN_TOUR, fin=FINI | {"final_response": reponse})
            rendu = self.lancer(code=0)["result"]
            self.assertLess(len(self.sortie.encode()), 4 * 1024 * 1024)
            self.assertTrue(rendu.endswith(reponse[-200_000:]), len(rendu))
        self.scenario(tours=UN_TOUR, fin={"failed": True, "error": "b" * 5_000_000 + " la fin"})
        self.assertTrue(self.lancer(code=1)["result"].endswith("bbb la fin"))
        self.assertLess(len(self.sortie.encode()), 4 * 1024 * 1024)
        # La clé s'ôte avant la coupe : sa fin ne reste pas au bord.
        for reste in range(len(rendu) - 40, len(rendu) + 2):
            main = une_main(key=CLE, output=mock.Mock())
            ligne = main.line("success", CLE + "a" * reste, None)
            self.assertNotIn(CLE[-4:], ligne["result"], reste)

    def test_une_fin_sans_texte_dit_sa_raison(self):
        self.scenario(tours=[], fin={"failed": True, "turn_exit_reason": "all_retries_exhausted"})
        self.assertIn("all_retries_exhausted", self.lancer(code=1)["result"])
        # Rien à dire, une erreur qui n'est pas un texte, rien du tout : une ligne sort quand même.
        for fin, dit in (
            ({"failed": True}, ""),
            ({"failed": True, "error": {"code": 500}}, "500"),
            (None, "Hermes stopped"),
        ):
            with self.subTest(fin=fin):
                self.scenario(tours=[], fin=fin)
                self.assertIn(dit, self.lancer(code=1)["result"])
        self.scenario(tours=[], fin={"failed": True, "error": "raté", "failure_reason": ["une liste"]})
        ligne = self.lancer(code=1)
        self.assertEqual((ligne["subtype"], ligne["result"]), ("error_during_execution", COURTE))
        self.scenario(tours=UN_TOUR, fin=FINI | {"final_response": None})
        self.assertEqual(self.lancer(code=0)["result"], "")
        self.scenario(tours=UN_TOUR, fin=FINI | {"final_response": ["un bloc"]})
        self.assertIn("un bloc", self.lancer(code=0)["result"])

    def test_une_panne_de_hermes_rend_toujours_une_ligne(self):
        for casse, dit in (
            ("import", "Hermes does not start: ImportError: une dépendance manque"),
            ("formation", "Hermes does not start: RuntimeError: l'agent ne se forme pas"),
            ("sortie", "Hermes does not start: SystemExit: les réglages ne se lisent pas"),
            ("en route", "Hermes stopped: RuntimeError: Hermes tombe"),
            ("sortie en route", "Hermes stopped: SystemExit: Hermes sort"),
            ("interruption en route", "Hermes stopped: KeyboardInterrupt: Hermes s'interrompt"),
        ):
            with self.subTest(casse=casse):
                self.scenario(tours=[jetons(entree=700)], fin=FINI, casse=casse)
                ligne = self.lancer(code=1)
                self.assertEqual(ligne["subtype"], "error_during_execution")
                self.assertIn(dit, ligne["result"])
                # Rien n'a été appelé, ou ce qui l'a été reste compté.
                self.assertEqual(ligne["usage"]["input_tokens"], 700 if "en route" in casse else 0)
                # Un agent formé se ferme, même après une panne.
                self.assertEqual(self.vu().get("ferme", False), "en route" in casse)
                self.assertEqual(list(self.tmp.iterdir()), [])

    def test_un_compte_illisible_ne_se_dit_jamais_zero(self):
        for compteur in COMPTEURS:
            with self.subTest(absent=compteur):
                self.scenario(tours=[jetons(entree=700)], fin=FINI, sans=compteur)
                self.assertIn(f"session_{compteur}_tokens", self.lancer(code=1)["result"])
                self.assertNotIn("consigne", self.vu(), "une main dont la dépense ne se lit pas ne part pas")
        depense = ("usage", "modelUsage", "total_cost_usd", "num_turns")
        for compteur, absents in (("session_output_tokens", depense), ("session_api_calls", ("num_turns",))):
            with self.subTest(perdu=compteur):
                self.scenario(tours=[jetons(entree=700)], fin=FINI, perdu=compteur)
                ligne = self.lancer(code=0)
                for cle in absents:
                    self.assertNotIn(cle, ligne)
                self.assertIn(compteur, self.erreurs)

    def test_le_resultat_part_avant_la_fermeture_et_y_survit(self):
        # Lydite refuse une main qui sort en erreur, même après un `success` (`finir`, src/branchements/claude.rs).
        for casse in ("fermeture", "sortie à la fermeture", "nettoyage", "fil bavard"):
            with self.subTest(casse=casse):
                self.scenario(tours=[jetons(entree=1)], fin=FINI, casse=casse)
                self.lancer(code=0)
                self.assertTrue(self.vu()["ferme"])
        self.scenario(tours=[jetons(entree=1)], fin=FINI, casse="fermeture muette")
        env = {"PATH": os.environ["PATH"], "HOME": str(self.maison), "TMPDIR": str(self.tmp)}
        tuyau = {"stdin": subprocess.PIPE, "stdout": subprocess.PIPE, "stderr": subprocess.DEVNULL}
        with subprocess.Popen(COMMANDE, cwd=self.bac, env=env, text=True, start_new_session=True, **tuyau) as main:
            # Tout le groupe : même un conducteur fautif ne laisse rien derrière l'essai.
            tuer = partial(os.killpg, main.pid, signal.SIGKILL)
            trop_tard = threading.Timer(30, tuer)
            trop_tard.start()
            try:
                main.stdin.write(json.dumps(self.demande()) + "\n")
                main.stdin.flush()
                self.assertIn('"subtype": "success"', main.stdout.readline())
            finally:
                trop_tard.cancel()
                tuer()

    def test_une_sortie_fermee_laisse_l_agent_se_fermer(self):
        lecture, ecriture = os.pipe()
        os.close(lecture)
        self.addCleanup(os.close, ecriture)
        env = {"PATH": os.environ["PATH"], "HOME": str(self.maison), "TMPDIR": str(self.tmp)}
        ou = {"stdout": ecriture, "stderr": subprocess.DEVNULL, "cwd": self.bac, "env": env}
        subprocess.run(COMMANDE, input=json.dumps(self.demande()).encode() + b"\n", timeout=30, check=False, **ou)
        self.assertTrue(self.vu()["ferme"])
        self.assertEqual(list(self.tmp.iterdir()), [])

    def test_une_demande_illisible_se_dit_sans_rien_lancer(self):
        sans_prix = self.demande()
        del sans_prix["prix"]
        demandes = [sans_prix, {"cle": CLE}, self.demande(modele=["m"]), self.demande(modele=None)]
        for demande in ("", "pas du json\n", "[]\n", *(json.dumps(demande) + "\n" for demande in demandes)):
            with self.subTest(demande=demande[:20]):
                ligne = self.lancer(demande, code=1)
                self.assertEqual(ligne["subtype"], "error_during_execution")
                self.assertIn("the request cannot be read", ligne["result"])
                self.assertEqual(list(self.tmp.iterdir()), [])
                self.assertNotIn(CLE, self.sortie + self.erreurs)
                self.assertFalse((self.code / "vu.json").exists())

    def test_un_argument_inconnu_ne_lance_rien(self):
        for drapeaux in (["--chek"], ["--check", "-v"]):
            with self.subTest(drapeaux=drapeaux):
                self.assertIn(drapeaux[-1], self.lancer(None, *drapeaux, code=1)["result"])
                self.assertFalse((self.code / "vu.json").exists())

    def test_un_disque_plein_se_dit(self):
        # Aucun fichier ne s'écrit : ni l'essai d'écriture de `tempfile`, ni l'état de Hermes.
        ligne = self.lancer(code=1, par=("sh", "-c", 'ulimit -f 0; exec "$0" "$@"'))
        self.assertIn("Hermes does not start", ligne["result"])

    # Ce que Hermes reçoit.

    def test_les_reglages_de_l_agent_un_par_un(self):
        self.lancer()
        vu = self.vu()
        self.assertEqual(vu["positionnels"], 0)
        self.assertEqual(
            vu["reglages"],
            {
                "base_url": "https://un.example/v1",
                "api_key": CLE,
                "model": "m",
                "max_iterations": 201,
                "enabled_toolsets": ["file", "terminal"],
                "quiet_mode": True,
                "skip_context_files": True,
                "skip_memory": True,
                "skip_background_review": True,
            },
        )
        self.assertEqual((vu["consigne"], vu["autres"]), ("Corrige.", []))
        self.assertIs(vu["sans_rechauffeur"], True)
        self.assertEqual(vu["dossier"], str(self.bac))

    def test_un_autre_fournisseur_ne_change_que_ce_que_la_demande_dit(self):
        self.lancer()
        premier = self.vu()["reglages"]
        self.lancer(self.demande(api="https://deux.example/api/v2", modele="Vendeur/Autre:libre"))
        attendu = premier | {"base_url": "https://deux.example/api/v2", "model": "Vendeur/Autre:libre"}
        self.assertEqual(self.vu()["reglages"], attendu)

    def test_les_reglages_de_hermes_un_par_un(self):
        self.lancer()
        vu = self.vu()
        # Un état neuf : ce fichier, et rien d'autre.
        self.assertEqual(list(vu["etat"]), ["home/config.yaml"])
        self.assertEqual(vu["import_etat"], vu["etat"], "il est écrit avant que la bibliothèque se charge")
        self.assertEqual(
            json.loads(vu["etat"]["home/config.yaml"]),
            {
                "agent": {
                    "offline_wait_minutes": 0,
                    "auto_recovery_cycles": 1,
                    "coding_context": "off",
                    "environment_probe": False,
                },
                "approvals": {"single_query_mode": "deny"},
                "compression": {"enabled": False},
                "display": {"file_mutation_verifier": False, "turn_completion_explainer": False},
                "model_catalog": {"enabled": False},
                "security": {"allow_lazy_installs": False},
            },
        )

    def test_les_variables_de_hermes_sont_celles_du_conducteur(self):
        # Le `HERMES_HOME` de la personne ne dit ni où est Hermes, ni où va l'état de la main.
        restes = {"HERMES_HOME": str(self.racine), "HERMES_YOLO_MODE": "1", "HERMES_INFERENCE_MODEL": "autre"}
        # Un Hermes donne le premier à chaque commande qu'il lance, donc à un Lydite lancé par lui.
        restes |= {"TERMINAL_CWD": str(self.racine), "TERMINAL_ENV": "ssh"}
        # Les autres passent : le mur donne son relais par des variables.
        autres = {"LANG": "C.UTF-8", "HTTPS_PROXY": "http://127.0.0.1:9", "UNE_AUTRE": "1"}
        self.lancer(env=restes | autres)
        vu = self.vu()
        # Posées avant que la bibliothèque se charge : elle en lit à son import.
        self.assertEqual(vu["import_env"], vu["env"])
        siennes = {nom: valeur for nom, valeur in vu["env"].items() if nom.startswith("HERMES_")}
        dossiers = [siennes.pop(f"HERMES_{nom}") for nom in ("HOME", "INSTALL_STATE_DIR", "GATEWAY_LOCK_DIR")]
        self.assertEqual(siennes, {"HERMES_SINGLE_QUERY_SESSION": "1", "HERMES_REDACT_SECRETS": "false"})
        self.assertFalse([nom for nom in vu["env"] if nom.startswith("TERMINAL_")])
        self.assertEqual(len(set(dossiers)), 3)
        for dossier in dossiers:
            self.assertTrue(Path(dossier).is_relative_to(self.tmp), dossier)
        self.assertEqual({nom: vu["env"].get(nom) for nom in autres}, autres)

    def test_l_etat_est_neuf_a_chaque_main_et_ne_reste_pas(self):
        avant = sorted(self.hermes.iterdir())
        dossiers = set()
        for _ in range(2):
            self.lancer()
            vu = self.vu()
            self.assertTrue(vu["ferme"])
            self.assertTrue(vu["etat_a_la_fin"], "l'agent se ferme avant que son état s'efface")
            dossiers.add(vu["env"]["HERMES_HOME"])
            self.assertEqual(list(self.tmp.iterdir()), [])
        self.assertEqual(len(dossiers), 2)
        self.assertEqual(sorted(self.hermes.iterdir()), avant)
        self.assertEqual(list(self.bac.iterdir()), [], "rien ne s'écrit dans le dossier de la tâche")
        self.scenario(tours=[], fin=FINI, casse="en route")
        self.lancer(code=1)
        self.assertEqual(list(self.tmp.iterdir()), [])

    def test_rien_ne_se_charge_du_depot(self):
        # Des fichiers du dépôt qui portent le nom d'un module ne sont pas lus à sa place.
        for nom in ("json", "hashlib", "tempfile", "run_agent", "sitecustomize"):
            (self.bac / f"{nom}.py").write_text("raise SystemExit('chargé du dépôt')\n", encoding="utf-8")
        self.lancer(code=0, env={"PYTHONPATH": str(self.bac)})
        vu = self.vu()
        self.assertTrue(vu["isole"])
        self.assertFalse(vu["ecrit_du_bytecode"])
        self.assertNotIn(str(self.bac), vu["chemins"])
        self.assertNotIn("", vu["chemins"])
        self.assertEqual(vu["chemins"][0], str(self.code))
        # Un `execv` : le programme que Lydite arrête est Hermes lui-même, et non le père d'un autre.
        self.assertEqual(vu["parent"], os.getpid())

    # La clé.

    def test_la_cle_n_est_ni_dans_une_variable_ni_dans_un_argument_ni_dans_un_fichier(self):
        self.lancer()
        vu = self.vu()
        self.assertEqual(vu["reglages"].pop("api_key"), CLE)
        self.assertIn(str(CONDUCTEUR), vu["argv"])
        self.assertNotIn(CLE, json.dumps(vu) + self.sortie + self.erreurs)
        # Aucun fichier de la machine de l'essai ne la porte, sauf la note où la fausse bibliothèque dit l'avoir reçue.
        fichiers = [f for f in self.racine.rglob("*") if f.is_file() and not f.is_symlink()]
        porteurs = [f for f in fichiers if CLE.encode() in f.read_bytes()]
        self.assertEqual(porteurs, [self.code / "vu.json"])

    def test_la_cle_ne_sort_pas_dans_la_ligne(self):
        self.scenario(tours=UN_TOUR, fin=FINI | {"final_response": f"la clé est {CLE}, et {CLE}."})
        self.assertEqual(self.lancer()["result"], "la clé est [key], et [key].")
        # Une clé que JSON écrit autrement qu'elle n'est s'ôte de même.
        cle = CLE + '"\\é'
        self.scenario(tours=UN_TOUR, fin=FINI | {"final_response": f"la clé est {cle}."})
        self.assertEqual(self.lancer(self.demande(cle=cle))["result"], "la clé est [key].")
        self.scenario(tours=[], fin={"failed": True, "error": f"refusé : {CLE}"})
        self.assertEqual(self.lancer()["result"], "refusé : [key]")
        # Un mot posé à la place d'une clé n'en est pas une : la réponse le garde.
        self.scenario(tours=UN_TOUR, fin=FINI | {"final_response": "RED: tests/test_none.py"})
        self.assertEqual(self.lancer(self.demande(cle="none"))["result"], "RED: tests/test_none.py")
        for longueur, dit in ((11, "a" * 11), (12, "[key]")):
            self.scenario(tours=UN_TOUR, fin=FINI | {"final_response": "a" * longueur})
            self.assertEqual(self.lancer(self.demande(cle="a" * longueur))["result"], dit)
        for casse in ("formation", "en route"):
            with self.subTest(casse=casse):
                self.scenario(tours=[], casse=casse, clef=CLE)
                self.assertIn("avec [key]", self.lancer(code=1)["result"])
                self.assertNotIn(CLE, self.sortie + self.erreurs)
        # Une clé lue d'un fichier traîne parfois une fin de ligne : une erreur la redit alors sans elle.
        self.scenario(tours=[], fin={"failed": True, "error": f"Illegal header value b'Bearer {CLE}\\n'"})
        self.assertNotIn(CLE, self.lancer(self.demande(cle=CLE + "\n"))["result"])
        self.assertEqual(self.vu()["reglages"]["api_key"], CLE)

    def test_ni_l_entree_ni_la_sortie_n_arrivent_a_hermes(self):
        self.lancer()
        entree, sortie, erreurs = self.vu()["fichiers_standard"]
        self.assertEqual(entree, "/dev/null")
        self.assertEqual(sortie, erreurs)
        self.assertEqual(self.vu()["herites"], [], "aucune commande ne reçoit la copie de la sortie")
        # Ce que Hermes et ses commandes écrivent va aux erreurs, et ne gêne pas la ligne.
        self.assertIn("bruit de Hermes", self.erreurs)
        self.assertIn("bruit d'une commande", self.erreurs)

    # Trouver Hermes.

    def test_le_python_est_celui_de_cette_installation(self):
        # Deux autres installations, l'une avant et l'autre après dans l'ordre des noms.
        for nom in ("0" * 16, "f" * 16):
            autre = self.faits.parent.with_name(nom)
            python = autre / "venv" / "bin" / "python"
            python.parent.mkdir(parents=True)
            python.write_text("#!/bin/sh\necho un autre Python >&2\nexit 3\n", encoding="utf-8")
            python.chmod(0o755)
            faits = {"packages": {"venv": {"environment": str(autre / "venv")}}}
            (autre / "facts.json").write_text(json.dumps(faits), encoding="utf-8")
        self.lancer(code=0)
        # Son environnement, et non le Python au bout du lien, qui n'a pas les bibliothèques de Hermes.
        self.assertEqual(self.vu()["environnement"], str(self.environnement))
        # La sienne perdue, aucune des deux autres ne la remplace.
        self.faits.unlink()
        self.assertIn("Hermes is not found", self.lancer(code=1)["result"])

    def test_un_code_derriere_un_lien_se_trouve_par_son_vrai_chemin(self):
        ailleurs = self.racine / "ailleurs"
        self.code.rename(ailleurs)
        self.code.symlink_to(ailleurs)
        shutil.rmtree(self.hermes / "installs")
        self.installer(ailleurs)
        self.lancer(code=0)
        self.assertEqual(self.vu()["environnement"], str(self.environnement))

    def test_une_mise_a_jour_de_hermes_se_suit(self):
        shutil.rmtree(self.faits.parent)
        self.installer(self.code, nom="environments/neuf/venv")
        self.lancer(code=0)
        self.assertEqual(self.vu()["environnement"], str(self.environnement))

    def test_un_hermes_absent_ou_illisible_se_dit(self):
        # Un Python qui ne se lance pas ; puis une mise à jour arrêtée en route, dont l'environnement n'est plus là.
        python = self.environnement / "bin" / "python"
        python.unlink()
        python.write_text("", encoding="utf-8")
        self.assertIn("Hermes is not found", self.lancer(code=1)["result"])
        shutil.rmtree(self.environnement)
        ligne = self.lancer(code=1)
        self.assertIn("Hermes is not found", ligne["result"])
        self.assertIn(str(self.environnement), ligne["result"])
        for contenu in ("pas du json", "{}", "[]", '{"packages": {"venv": null}}'):
            with self.subTest(contenu=contenu):
                self.faits.write_text(contenu, encoding="utf-8")
                self.assertIn("Hermes is not found", self.lancer(code=1)["result"])
        self.faits.unlink()
        self.assertIn(str(self.faits), self.lancer(code=1)["result"])
        shutil.rmtree(self.code)
        ligne = self.lancer(code=1)
        self.assertIn(str(self.code), ligne["result"])
        self.assertEqual(ligne["usage"]["input_tokens"], 0)
        # Un modèle, même inconnu : sans lui, Lydite ne distingue pas ce zéro d'un compte perdu.
        self.assertEqual(list(ligne["modelUsage"]), ["unknown"])

    # Le mode à blanc.

    def test_le_mode_a_blanc_forme_l_agent_sans_appel_et_dit_les_versions(self):
        demande = self.demande()
        del demande["cle"], demande["consigne"]
        ligne = self.lancer(demande, "--check", code=0)
        self.assertEqual((ligne["found"], ligne["tried"]), ("9.8.7", "1.1.3"))
        self.assertIn("9.8.7", ligne["result"])
        self.assertIn("1.1.3", ligne["result"])
        self.assertEqual((ligne["total_cost_usd"], ligne["num_turns"]), (0, 0))
        vu = self.vu()
        self.assertNotIn("consigne", vu)
        self.assertEqual(vu["reglages"]["enabled_toolsets"], ["file", "terminal"])
        self.assertTrue(vu["ferme"])

    def test_une_version_inconnue_se_dit_et_n_arrete_rien(self):
        self.scenario(casse="version")
        ligne = self.lancer(self.demande(), "--check", code=0)
        self.assertNotIn("found", ligne)
        self.assertIn("(no version)", ligne["result"])
        # Le module d'une autre version de Hermes : vide, ou fait autrement.
        module = self.code / "hermes_cli" / "version_info.py"
        for contenu in ("", "def get_version_info():\n    return None\n"):
            with self.subTest(contenu=contenu):
                module.write_text(contenu, encoding="utf-8")
                self.assertNotIn("found", self.lancer(self.demande(), "--check", code=0))

    def test_le_mode_a_blanc_rate_quand_l_agent_ne_se_forme_pas(self):
        for panne in ({"casse": "import"}, {"casse": "formation"}, {"casse": "sortie"}, {"sans": "cache_read"}):
            with self.subTest(panne=panne):
                self.scenario(**panne)
                self.assertIn("Hermes does not start", self.lancer(self.demande(), "--check", code=1)["result"])


if __name__ == "__main__":
    unittest.main()
