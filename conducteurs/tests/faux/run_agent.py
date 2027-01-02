"""Une fausse bibliothèque de Hermes : elle note ce qu'elle reçoit, et joue le scénario que l'essai lui donne.

Le scénario (`scenario.json`, à côté d'elle) : `tours`, une liste de jetons ajoutés tour après tour, où une liste dans
la liste est un tour de plusieurs appels (une réponse coupée, redemandée sans rappel) ; `sans_flux`, pour l'autre
méthode par où Hermes appelle le modèle ; `fin`, ce que rend `run_conversation` (`null` : rien) ; et des pannes :
`casse`, son nom (`rappel` : elle n'appelle plus le rappel ; `détour` : elle n'appelle plus le modèle par ces deux
méthodes ; `détour ensuite` : sauf le premier appel ; `détour non compté` ; `rappel et détour`, `rappel et détour
ensuite` ; `méthode` : la seconde n'existe plus ; `méthode nulle` : elle ne s'appelle plus ; `compte en route` : une
réponse de plus se compte à chaque lecture, une fois la conversation finie ; `lente` : elle ne finit que si on l'arrête
; `finie à l'arrêt` : de même, son travail fait ; `sourde` : même pas ; `sourde et lente à compter` : de même, et son
compte met une demi-seconde à se lire ; `finie au second arrêt` : son travail fait, mais il faut l'arrêter deux fois ;
`rappel après l'arrêt` : de même après un seul, et le rappel vient encore ; `compte après l'arrêt` : l'appel en cours se
compte une fois l'arrêt demandé, et elle ne finit pas ; `formation sans fin`) ; `sans`, un compteur que l'agent n'a pas
; `perdu`, un attribut qui disparaît après le premier tour. Ce qu'elle a vu va dans `vu.json`, à côté aussi.
"""

import errno
import itertools
import json
import os
import sys
import tempfile
import threading
import time
from pathlib import Path

ICI = Path(__file__).parent
COMPTEURS = ("input", "output", "cache_read", "cache_write", "reasoning")
SANS_RAPPEL = ("rappel", "rappel et détour", "rappel et détour ensuite")

scenario = json.loads((ICI / "scenario.json").read_text(encoding="utf-8"))
vu = {}


def noter(**quoi):
    vu.update(quoi)
    (ICI / "vu.json").write_text(json.dumps(vu), encoding="utf-8")


def herite(numero):
    # Le descripteur de la liste elle-même est déjà refermé.
    try:
        return os.get_inheritable(numero)
    except OSError:
        return False


def fichiers(dossier):
    return {
        str(chemin.relative_to(dossier)): chemin.read_text(encoding="utf-8", errors="replace")
        for chemin in Path(dossier).rglob("*")
        if chemin.is_file() and not chemin.is_symlink()
    }


def bavarder():
    while True:
        sys.stderr.write("un fil de Hermes écrit encore\n")


def rate_le_nettoyage(*_, **__):
    raise OSError(errno.ENOTEMPTY, "un fil de Hermes y écrit encore")


noter(
    import_env=dict(os.environ),
    import_etat=fichiers(Path(os.environ.get("HERMES_HOME", "/nulle/part/home")).parent),
    argv=sys.orig_argv,
    environnement=sys.prefix,
    parent=os.getppid(),
    isole=bool(sys.flags.isolated),
    chemins=sys.path,
    ecrit_du_bytecode=not sys.dont_write_bytecode,
)
if scenario.get("casse") == "import":
    raise ImportError("une dépendance manque")


class AIAgent:
    def __init__(self, *args, **reglages):
        casse = scenario.get("casse")
        if casse == "formation":
            raise RuntimeError("l'agent ne se forme pas avec " + str(scenario.get("clef", "")))
        if casse == "sortie":
            raise SystemExit("les réglages ne se lisent pas")
        if casse == "formation sans fin":
            threading.Event().wait()
        self.step_callback = reglages.pop("step_callback", None)
        # Tout le dossier du conducteur, et non le seul `HERMES_HOME`.
        noter(positionnels=len(args), reglages=reglages, etat=fichiers(Path(os.environ["HERMES_HOME"]).parent))
        noter(formation_env=dict(os.environ))
        if not reglages.get("api_key"):
            raise RuntimeError("No LLM provider configured")  # le vrai en cherche une autre, puis finit ainsi
        self.session_api_calls = 0
        for compteur in COMPTEURS:
            if compteur != scenario.get("sans"):
                setattr(self, f"session_{compteur}_tokens", 0)
        self.interrompu, self.arrets, self.appels = None, 0, 0
        if casse == "méthode":
            del AIAgent._interruptible_api_call
        if casse == "méthode nulle":
            self._interruptible_api_call = None

    def interrupt(self, message=None, **_):
        self.interrompu = message or "interrompu"
        self.arrets += 1

    def _repondre(self, jetons):
        self.appels += 1
        self.session_api_calls = self.appels
        for compteur, nombre in jetons.items():
            nom = f"session_{compteur}_tokens"
            setattr(self, nom, getattr(self, nom, 0) + nombre)
        return jetons

    # Les deux chemins de Hermes vers le modèle ; le premier s'appelle avec un argument nommé.
    def _interruptible_streaming_api_call(self, demande, *, on_first_delta=None):
        on_first_delta()
        return self._repondre(demande)

    def _interruptible_api_call(self, demande):
        return self._repondre(demande)

    def _demander(self, jetons):
        casse = scenario.get("casse")
        ensuite = casse in ("détour ensuite", "rappel et détour ensuite")
        if casse in ("détour", "rappel et détour") or (ensuite and self.appels):
            reponse = self._repondre(jetons)
        elif casse == "détour non compté":
            reponse = jetons
        elif scenario.get("sans_flux"):
            reponse = self._interruptible_api_call(jetons)
        else:
            reponse = self._interruptible_streaming_api_call(jetons, on_first_delta=lambda: None)
        if reponse is not jetons:
            raise RuntimeError("la réponse du modèle est perdue")

    def run_conversation(self, user_message, **autres):
        noter(
            menees=vu.get("menees", 0) + 1,
            consigne=user_message,
            autres=sorted(autres),
            env=dict(os.environ),
            dossier=os.getcwd(),
            fichiers_standard=[os.readlink(f"/proc/self/fd/{numero}") for numero in range(3)],
            herites=[int(nom) for nom in os.listdir("/proc/self/fd") if int(nom) > 2 and herite(int(nom))],
            sans_rechauffeur=getattr(self, "_skip_prompt_cache_warming", False),
        )
        # Le vrai laisse un fichier là où pointe `TMPDIR` ; d'autres suivent le module `tempfile`.
        Path(os.environ["TMPDIR"], "hermes-snap-x.sh").touch()
        os.close(tempfile.mkstemp()[0])
        print("bruit de Hermes")
        os.write(1, b"bruit d'une commande\n")
        for tour in scenario.get("tours", []):
            if self.step_callback and scenario.get("casse") not in SANS_RAPPEL:
                # Hermes avale ce que lève ce rappel : un arrêt par une exception ne l'arrêterait pas.
                try:
                    self.step_callback(self.appels + 1, [])
                except Exception:  # noqa: BLE001 (comme lui)
                    noter(rappel_leve=True)
            if self.interrompu:
                break
            try:
                for jetons in tour if isinstance(tour, list) else [tour]:
                    self._demander(jetons)
            except InterruptedError:  # comme lui : un appel interrompu finit le tour
                break
            if scenario.get("perdu"):
                delattr(self, scenario["perdu"])
        noter(appels=self.appels, interrompu=self.interrompu)
        casse = scenario.get("casse")
        if casse == "sourde et lente à compter":
            compte = self.session_input_tokens
            AIAgent.session_input_tokens = property(lambda _: time.sleep(0.5) or compte)
        finie = casse in ("finie à l'arrêt", "finie au second arrêt", "rappel après l'arrêt")
        sourde = casse in ("sourde", "sourde et lente à compter")
        attendus = 2 if casse == "finie au second arrêt" else 1
        while sourde or ((finie or casse == "lente") and self.arrets < attendus):
            time.sleep(0.01)
        if casse == "compte après l'arrêt":
            while not self.interrompu:
                time.sleep(0.01)
            self.session_input_tokens += 2_000_000
            threading.Event().wait()
        if casse == "rappel après l'arrêt":
            self.step_callback(self.appels + 1, [])
        if casse == "compte en route":
            comptes = itertools.count(self.session_input_tokens, 1000)
            AIAgent.session_input_tokens = property(lambda _: next(comptes))
        if casse == "arrêt" and self.interrompu:
            raise RuntimeError("Hermes tombe en s'arrêtant")
        if casse == "en route":
            raise RuntimeError("Hermes tombe avec " + str(scenario.get("clef", "")))
        if casse == "sortie en route":
            raise SystemExit("Hermes sort")
        if casse == "interruption en route":
            raise KeyboardInterrupt("Hermes s'interrompt")
        fin = {"final_response": None, "completed": False, "failed": False, "partial": False, "interrupted": False}
        if self.interrompu and not finie:
            fin.update(interrupted=True, turn_exit_reason="interrupted_by_user", final_response="Interrompu.")
            return fin
        rendu = scenario.get("fin", {})
        return None if rendu is None else fin | rendu

    def close(self):
        noter(ferme=True, etat_a_la_fin=fichiers(Path(os.environ["HERMES_HOME"]).parent))
        if scenario.get("casse") == "fermeture":
            raise RuntimeError("la fermeture rate")
        if scenario.get("casse") == "sortie à la fermeture":
            raise SystemExit("Hermes sort en se fermant")
        if scenario.get("casse") == "nettoyage":
            os.rmdir = rate_le_nettoyage
        if scenario.get("casse") == "fil bavard":
            threading.Thread(target=bavarder, daemon=True).start()
        if scenario.get("casse") == "fermeture muette":
            # Le résultat doit être déjà écrit, et vidé, quand la fermeture ne finit pas.
            threading.Event().wait()
