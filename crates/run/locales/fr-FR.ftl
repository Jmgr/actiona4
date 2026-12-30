run-no-args =
    Actiona Run est un outil en ligne de commande.

    Exemples d’utilisation dans un terminal :
      actiona-run script.ts
      actiona-run script.actiona
      actiona-run repl

    Pour afficher l’aide complète, exécutez :
      actiona-run --help
run-exit-status = actiona-run s’est terminé avec le statut { $status }
run-setup = Configuration initiale
run-add-path = Ajouter actiona-run au PATH ?
run-check-updates = Rechercher automatiquement les mises à jour ?
run-telemetry = Aider à améliorer Actiona en partageant des données d’utilisation anonymes ?
run-export-path = Pour utiliser actiona-run dans cette session, exécutez :
run-restart-terminal = Redémarrez votre terminal pour appliquer la modification du PATH.
run-setup-finished = Configuration terminée
run-hidden = masqué
run-repl-welcome = Actiona Run 💻 Console interactive (REPL)
run-repl-help =
    Appuyez sur Ctrl+D ou saisissez « .exit » pour quitter.
    Saisissez « .help » pour afficher l’aide.
run-repl-keyboard =
    Raccourcis clavier :
      Ctrl+C  Annuler la saisie
      Ctrl+D  Quitter la console
run-repl-await = (conseil : appelez { $code })
run-repl-exit = (conseil : appuyez sur Ctrl+D pour quitter)

ai-key = Saisissez la clé API de { $provider } ({ $name })
ai-remove = Supprimer la connexion { $provider } ({ $name }) et sa clé enregistrée ?
ai-tested = Le catalogue de modèles est accessible pour { $provider } ({ $name }).
ai-added = Connexion ajoutée.
ai-rename-warning = Attention, les scripts qui utilisent l’ancien nom de connexion peuvent nécessiter une modification.
ai-updated = Connexion mise à jour.
ai-remove-warning = Attention, les scripts qui utilisent ce nom de connexion risquent de ne plus fonctionner.
ai-cancelled = Opération annulée.
ai-removed = Connexion supprimée.
ai-provider-updated = Connexion par défaut du fournisseur mise à jour.
ai-capability-updated = Connexion par défaut de la fonctionnalité mise à jour.
ai-capability-cleared = Connexion par défaut de la fonctionnalité supprimée.
ai-catalogue = catalogue
ai-unsupported = non pris en charge
ai-unknown = inconnu
ai-model-warning = Impossible de lire les détails de { $model } ({ $error })
ai-empty = Le catalogue de modèles est vide.
ai-context = Fenêtre de contexte de { $count } jetons
ai-pricing = Tarif de base en USD par million de jetons  entrée { $input }  sortie { $output }
ai-kind = TYPE
ai-model-name = NOM AFFICHÉ
ai-capabilities = FONCTIONNALITÉS (autres inconnues)
ai-provider = FOURNISSEUR
ai-name = NOM
ai-locality = EMPLACEMENT
ai-api-key = CLÉ API
ai-default = DÉFAUT
ai-models = URL  MODÈLE DE TEXTE  MODÈLE D’IMAGE
ai-configured = Configurée
ai-none = Aucune
ai-provider-capabilities = FONCTIONNALITÉS (? = inconnue)
ai-required = Requise
ai-optional = Facultative
ai-scope = PORTÉE
ai-capability = FONCTIONNALITÉ

update-available = Mise à jour d’Actiona Run disponible
update-available-body = La version { $version } est disponible. Téléchargement : { $url }
update-failed = Impossible de rechercher les mises à jour d’Actiona Run
update-failed-body = Les dernières recherches de mises à jour ont échoué. Consultez { $url } pour vérifier si une nouvelle version est disponible.
update-download = Télécharger
update-website = Ouvrir le site
update-current = { $app } est à jour (version { $version }).
update-heading = NOUVELLE VERSION DISPONIBLE
update-now = à l’instant
update-ago = il y a { $duration }
update-details =
    Vous utilisez la version { $current } de { $app }.
    La dernière version, { $latest }, est sortie { $when }.
update-summary = Nouvelle version de { $app } disponible : { $latest } (version actuelle : { $current }). Téléchargement : { $url }

init-created = Fichier créé : { $path }
init-updated = Fichier mis à jour : { $path }
init-skip-config = Fichier tsconfig.json ignoré (déjà présent)
init-skip-types = Fichier index.d.ts ignoré (déjà à jour)
macro-recording = Enregistrement en cours… Appuyez sur { $keys } pour arrêter.
macro-timeout = (délai : { $duration })
macro-recorded = { $count } événements enregistrés ({ $duration }).
macro-saved = Enregistrement dans { $path }
macro-loaded = Macro chargée : { $count } événements, { $duration }.
macro-replay = Lecture à la vitesse { $speed }×…
macro-playing = Lecture : { $done }/{ $total } événements ({ $percent } %)
macro-done = Terminé.

ai-unknown-provider = Fournisseur d’IA inconnu. Consultez `actiona-run ai providers`.
ai-scope-error = La portée doit être any, local ou cloud.
ai-unknown-capability = Fonctionnalité inconnue. Consultez `actiona-run ai providers`.
ai-invalid-url = URL du serveur non valide.
ai-key-read = Impossible de lire la clé API sur l’entrée standard.
ai-key-encoding = La clé API doit être encodée en UTF-8.
ai-key-lines = La clé API doit tenir sur une seule ligne.
ai-key-empty = La clé API ne peut pas être vide.
ai-key-redirect = Redirigez l’entrée standard pour --key-stdin ou utilisez --with-key.
ai-key-required = Clé API requise. Utilisez --key-stdin avec une entrée redirigée.
ai-edit-empty = Indiquez une modification. Consultez `actiona-run ai edit --help`.
ai-remove-confirm = Utilisez --yes pour supprimer une connexion sans terminal interactif.
