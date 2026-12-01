# StreamAlert - Cahier des charges et plan de développement

**Version :** 1.0  
**Statut :** Initialisation du projet  
**Plateforme cible :** Windows 11  
**Langage principal :** Rust

---

# 1. Contexte du projet

StreamAlert est une application desktop native Windows développée en Rust. Son objectif est de permettre la gestion des événements programmés et l'envoi automatique de notifications locales avant leur commencement.

Le projet est né d'un besoin concret : recevoir des rappels avant les streams communautaires de World of Warships, sans devoir surveiller constamment un calendrier ou une page Web.

L'application doit pouvoir fonctionner en arrière-plan, démarrer automatiquement avec Windows et afficher des notifications natives à des horaires prédéfinis.

À terme, StreamAlert ne sera pas limité aux streams de jeux vidéo. Il pourra également gérer :
- Les rendez-vous professionnels.
- Les réunions.
- Les événements personnels.
- Les échéances et tâches programmées.
- Les événements importés depuis des fichiers ICS.

Le projet doit rester léger, autonome, extensible et utilisable sans abonnement ni infrastructure serveur.

# 2. Objectifs du projet

Les principaux objectifs sont :

1. Développer une application Windows native en Rust.
2. Fournir une interface graphique simple et moderne.
3. Permettre la création et la gestion d'événements.
4. Programmer plusieurs rappels pour chaque événement.
5. Envoyer des notifications natives Windows.
6. Fonctionner en arrière-plan sans garder la fenêtre principale ouverte.
7. Démarrer automatiquement à l'ouverture de session Windows.
8. Conserver les événements et les paramètres dans une base SQLite.
9. Importer et exporter des événements au format ICS.
10. Permettre une évolution future vers plusieurs catégories de calendriers.

# 3. Choix technologiques

| Technologie | Utilisation |
|---|---|
| Rust | Langage principal |
| egui | Interface graphique |
| eframe | Framework desktop pour egui |
| SQLite | Stockage local |
| rusqlite | Communication avec SQLite |
| chrono | Gestion des dates et heures |
| serde | Sérialisation et désérialisation |
| serde_json | Configuration JSON |
| uuid | Identifiants uniques |
| tokio | Exécution asynchrone |
| tray-icon | Icône dans la zone de notification |
| windows | Accès aux API Windows |
| tracing | Logs et diagnostic |
| dirs | Gestion des répertoires système |

Les dépendances devront être vérifiées pour leur compatibilité avec Windows 11 et les versions de Rust utilisées.

# 4. Architecture technique

L'application adoptera une architecture modulaire en couches.

## 4.1. Presentation Layer

Responsable de l'interface graphique et des interactions utilisateur.

Composants :
- Dashboard.
- Gestion des événements.
- Paramètres.
- System Tray.

Technologies : egui et eframe.

## 4.2. Application Layer

Contient la logique métier.

Responsabilités :
- Création et modification des événements.
- Gestion des rappels.
- Calcul des prochaines notifications.
- Gestion des paramètres.
- Coordination des différents modules.

## 4.3. Infrastructure Layer

Responsable de la persistance des données.

Composants :
- Connexion SQLite.
- Repositories.
- Migrations SQL.
- Gestion des paramètres.

## 4.4. Notification Layer

Responsable de l'envoi des notifications.

Responsabilités :
- Détection des rappels arrivés à échéance.
- Vérification des notifications déjà envoyées.
- Envoi des notifications natives Windows.
- Enregistrement de l'historique des notifications.

## 4.5. Platform Layer

Contient les fonctionnalités spécifiques à Windows.

Responsabilités :
- Notifications Windows Toast.
- Démarrage automatique.
- System Tray.
- Gestion des interactions avec le système.

# 5. Arborescence du projet

```text
stream-alert/
│
├── Cargo.toml
├── Cargo.lock
├── README.md
├── .gitignore
│
├── assets/
│   └── icons/
│       └── app.ico
│
├── migrations/
│   └── 001_initial.sql
│
├── src/
│   ├── main.rs
│   ├── app.rs
│   │
│   ├── models/
│   │   ├── mod.rs
│   │   ├── event.rs
│   │   ├── reminder.rs
│   │   └── settings.rs
│   │
│   ├── database/
│   │   ├── mod.rs
│   │   ├── connection.rs
│   │   └── event_repository.rs
│   │
│   ├── scheduler/
│   │   ├── mod.rs
│   │   └── reminder_scheduler.rs
│   │
│   ├── notifications/
│   │   ├── mod.rs
│   │   └── windows_toast.rs
│   │
│   ├── platform/
│   │   ├── mod.rs
│   │   ├── autostart.rs
│   │   └── system_tray.rs
│   │
│   └── ui/
│       ├── mod.rs
│       ├── dashboard.rs
│       ├── events.rs
│       └── settings.rs
│
└── tests/
```

La base de données sera créée dans :

```text
%LOCALAPPDATA%\StreamAlert\streamalert.db
```

Les fichiers de configuration et les journaux seront également stockés dans le répertoire applicatif approprié.

# 6. Fonctionnalités attendues

## 6.1. Dashboard

Le tableau de bord devra afficher :
- Le prochain événement.
- Un compte à rebours.
- Les événements du jour.
- Les événements à venir.
- Les événements récemment terminés.
- Le nombre de rappels configurés.

## 6.2. Gestion des événements

L'utilisateur doit pouvoir :
- Créer un événement.
- Modifier un événement.
- Supprimer un événement.
- Activer ou désactiver un événement.
- Définir un titre et une description.
- Définir une date et une heure de début.
- Définir une date et une heure de fin.
- Configurer des rappels personnalisés.

**Préchargement initial :** au premier démarrage, StreamAlert ajoute une fois les streams annoncés avec une heure précise dans [le programme officiel de décembre 2026](https://worldofwarships.com/fr/news/community/community-drops-december-26/). Les heures sont stockées en UTC et les listes sont regroupées par mois :

| Date | Stream | Horaire UTC |
|---|---|---|
| 4 décembre 2026 | Tchèque | 17:00–19:00 |
| 8 décembre 2026 | Français | 17:00–19:00 |
| 9 décembre 2026 | Allemand | 17:00–19:00 |
| 16 décembre 2026 | Polonais | 17:00–19:00 |
| 17 décembre 2026 | Anglais | Début à 17:00 |

L'article mentionne aussi Armchair Admirals le 11 décembre, sans heure de début; cet événement n'est pas préchargé afin de ne pas inventer d'horaire.

## 6.3. Gestion des rappels

Configuration par défaut :

| Rappel | Moment |
|---|---|
| Premier | 15 minutes avant |
| Deuxième | 10 minutes avant |
| Troisième | 5 minutes avant |
| Quatrième | À l'heure exacte |

Chaque rappel doit être indépendant.

L'utilisateur pourra modifier les délais et activer ou désactiver certains rappels.

## 6.4. Notifications Windows

Les notifications devront :
- Utiliser le système natif Windows.
- Afficher le titre de l'événement.
- Afficher le délai restant.
- Afficher une description courte.
- Fonctionner lorsque la fenêtre principale est masquée.
- Être enregistrées dans l'historique.

Exemple :

**Stream World of Warships**

Le stream commence dans 15 minutes.

Date : 17 décembre 2026  
Heure : 17h00

## 6.5. System Tray

L'application devra rester accessible depuis la zone de notification Windows.

Actions disponibles :
- Ouvrir StreamAlert.
- Afficher les prochains événements.
- Ajouter un événement.
- Suspendre les notifications.
- Quitter complètement l'application.

La fermeture de la fenêtre principale devra masquer l'application plutôt que terminer le processus.

## 6.6. Démarrage automatique

StreamAlert devra démarrer automatiquement à l'ouverture de session Windows.

Le mécanisme de démarrage devra être configurable dans les paramètres.

L'utilisateur devra pouvoir :
- Activer le démarrage automatique.
- Désactiver le démarrage automatique.
- Vérifier son état.

## 6.7. Import et export ICS

L'application devra prendre en charge le format iCalendar `.ics`.

Fonctionnalités :
- Importer un fichier ICS.
- Lire les événements et leurs dates.
- Importer plusieurs événements.
- Éviter les doublons lorsque cela est possible.
- Exporter les événements sélectionnés.
- Exporter un calendrier complet.

Les fuseaux horaires devront être correctement interprétés.

# 7. Modèle de données SQLite

## 7.1. Table events

| Champ | Type | Description |
|---|---|---|
| id | TEXT | Identifiant UUID |
| title | TEXT | Titre |
| description | TEXT | Description |
| starts_at | INTEGER | Timestamp UTC |
| ends_at | INTEGER | Timestamp UTC |
| enabled | INTEGER | État actif |
| created_at | INTEGER | Date de création |
| updated_at | INTEGER | Date de modification |

## 7.2. Table reminders

| Champ | Type | Description |
|---|---|---|
| id | INTEGER | Identifiant |
| event_id | TEXT | Référence événement |
| minutes_before | INTEGER | Délai avant événement |
| notified | INTEGER | État de notification |
| notified_at | INTEGER | Date d'envoi |

Une contrainte d'unicité devra empêcher la création de rappels identiques pour un même événement.

## 7.3. Table settings

Contiendra les paramètres de l'application :
- Démarrage automatique.
- Notifications activées.
- Thème graphique.
- Fuseau horaire.
- Délais de rappel par défaut.

# 8. Fonctionnement du Reminder Scheduler

Le scheduler est l'un des composants les plus importants de StreamAlert.

Son fonctionnement :

1. Charger les événements actifs depuis SQLite.
2. Identifier les rappels dont l'heure est arrivée.
3. Vérifier que le rappel n'a pas déjà été envoyé.
4. Envoyer la notification Windows.
5. Enregistrer la notification comme envoyée.
6. Continuer la surveillance des prochains événements.

Le scheduler doit être résistant aux redémarrages.

Une notification ne doit jamais être envoyée deux fois pour le même rappel.

Si l'ordinateur est éteint au moment d'un rappel, l'application ne devra pas envoyer toutes les anciennes notifications au démarrage. Elle devra identifier les rappels manqués et les ignorer ou appliquer une politique configurable.

Les calculs horaires devront être basés sur des timestamps UTC et les conversions locales devront respecter le fuseau horaire.

# 9. Sécurité et fiabilité

Exigences :
- Stockage local des données.
- Aucune transmission de données personnelles vers un serveur.
- Requêtes SQL paramétrées.
- Gestion correcte des erreurs.
- Logs structurés.
- Protection contre les notifications en double.
- Sauvegarde et restauration de la base SQLite.
- Gestion des interruptions et redémarrages.
- Vérification des chemins et des permissions Windows.

# 10. Feuille de route de développement

## Phase 1 - Initialisation

- [x] Vérifier l'installation de Rust.
- [x] Vérifier Cargo.
- [x] Créer le projet.
- [x] Initialiser Git.
- [x] Ajouter les premières dépendances.
- [x] Vérifier la compilation.

## Phase 2 - Structure et configuration

- [x] Créer l'arborescence modulaire.
- [x] Créer les modules Rust.
- [x] Définir les modèles de données.
- [x] Définir la configuration de l'application.
- [x] Configurer les logs.

## Phase 3 - Base de données

- [x] Configurer SQLite.
- [x] Créer les migrations.
- [x] Créer la table events.
- [x] Créer la table reminders.
- [x] Créer la table settings.
- [x] Développer les repositories.
- [x] Tester les opérations CRUD.

## Phase 4 - Gestion des événements

- [x] Créer les événements.
- [x] Modifier les événements.
- [x] Supprimer les événements.
- [x] Activer et désactiver les événements.
- [x] Gérer les dates et heures.
- [x] Configurer les rappels.

## Phase 5 - Reminder Scheduler

- [x] Développer le scheduler.
- [x] Détecter les rappels arrivés à échéance.
- [x] Empêcher les doublons.
- [x] Persister l'état des rappels.
- [x] Gérer les redémarrages.
- [x] Tester les différents délais.

## Phase 6 - Notifications Windows

- [x] Intégrer les notifications natives.
- [x] Définir les modèles de notifications.
- [x] Afficher les notifications.
- [ ] Enregistrer l'identité de l'application (AUMID) pour les applications desktop.
- [ ] Tester les notifications en arrière-plan.
- [ ] Vérifier leur fonctionnement après redémarrage.

## Phase 7 - Interface graphique

- [x] Configurer egui et eframe.
- [x] Développer le Dashboard.
- [x] Développer la gestion des événements.
- [x] Développer les paramètres.
- [x] Ajouter les formulaires.
- [x] Ajouter la navigation.
- [x] Améliorer l'expérience utilisateur.

## Phase 8 - System Tray et démarrage automatique

- [x] Intégrer System Tray.
- [x] Ajouter les actions du menu contextuel.
- [x] Gérer la fermeture de la fenêtre.
- [x] Configurer le démarrage automatique.
- [ ] Tester le lancement avec Windows.

## Phase 9 - Import et export ICS

- [x] Intégrer un parseur ICS.
- [x] Importer les événements.
- [x] Gérer les fuseaux horaires.
- [x] Détecter les doublons.
- [x] Exporter les événements.

## Phase 10 - Tests et optimisation

- [x] Tests unitaires.
- [x] Tests d'intégration.
- [x] Tests de notifications.
- [x] Tests de persistance.
- [x] Tests de redémarrage.
- [ ] Tests de consommation mémoire.
- [x] Gestion des erreurs.

## Phase 11 - Compilation et distribution

- [x] Compiler en mode Release.
- [x] Générer l'exécutable Windows.
- [ ] Créer un installateur.
- [x] Configurer les métadonnées de l'application.
- [ ] Publier sur GitHub Releases.
- [ ] Documenter l'installation et l'utilisation.

# 11. Critères de validation

StreamAlert sera considéré comme fonctionnel lorsque :

- L'application démarre correctement sur Windows 11.
- Un événement peut être créé et conservé dans SQLite.
- Les quatre rappels sont déclenchés aux heures prévues.
- Une notification Windows apparaît pour chaque rappel.
- Les notifications ne sont pas dupliquées.
- Le scheduler continue de fonctionner lorsque la fenêtre est masquée.
- L'application démarre automatiquement à la connexion Windows.
- Les données persistent après redémarrage.
- L'import et l'export ICS fonctionnent correctement.

# 12. Évolutions futures

Les évolutions possibles comprennent :

- Synchronisation entre plusieurs appareils.
- Synchronisation Google Calendar et Microsoft Outlook.
- Notifications Push sur mobile.
- Récupération automatique des événements depuis des sources Web.
- Gestion de plusieurs profils de rappels.
- Calendriers partagés.
- Mise à jour automatique de l'application.
- Statistiques sur les événements et rappels.

Ces fonctionnalités ne font pas partie du MVP.

# 13. Périmètre du MVP

La première version devra rester simple et concentrée sur les fonctionnalités essentielles :

1. Application Windows native.
2. Interface egui.
3. Base SQLite.
4. Création et gestion des événements.
5. Rappels personnalisables.
6. Notifications natives Windows.
7. Exécution en arrière-plan.
8. Démarrage automatique.
9. Import et export ICS.

Aucun backend distant ne sera nécessaire.

---

**Principe de développement :** construire progressivement une application fiable, modulaire et maintenable, en validant chaque composant avant de passer au suivant.

**Priorité immédiate :** finaliser l'enregistrement AUMID et valider les notifications Windows, puis intégrer leur exécution dans l'application.