# NViewer
   
Visionneuse de photos locale avec catalogue et Timeline. Cette application a été pensée pour une utilisation simple, légère et rapide.  
Aucune IA dans l’application, aucune retouche d’image possible, pas de suppression de fichiers.  
Application Windows construite avec Tauri 2 et Rust, version exécutable ou installable.  
Formats pris en charge : JPEG, PNG, GIF, WebP, BMP (pas de RAW ni HEIC).  

## Fonctionnalités  
   
- Catalogue : aucune photo n'est copiée ni modifiée, le catalogue ne stocke que les chemins des dossiers suivis et relit les fichiers à chaque lancement.  
- Vue Galerie: une tuile par dossier avec miniature de couverture, navigation de dossier en dossier par double-clic.  
- Arborescence complète dans le menu latéral : tous les niveaux de sous-dossiers avec compteur de fichiers.  
- Vue Timeline : toutes les photos sont groupées par année, mois et jour, avec un sommaire des mois en colonne.  
- Visionneuse : zoom molette centré sur le curseur (1× à 800 %), double-clic ajusté ↔ taille réelle (100 %), main pour déplacer l'image zoomée, indicateur de pourcentage, flèches clavier, plein écran (touche `F`).  
- Bandeau de détails (appareil, objectif, ISO, distance focale, exposition).
- Dates de prise de vue (EXIF).
- Affichage avec ou sans détails (Nom du fichier, dossier, date de prise de vue).
- Recherche par nom de fichier.  
- Multi-langue (Français/Anglais).
   
## Utilisation  
   
1. Ajouter un dossier : choisissez le dossier parent (ex. « Vacances ») — les sous-dossiers sont détectés automatiquement et l'arborescence est conservée.  
2  « Dossiers suivis » : Tous les dossiers parents ajoutés — « Tous » : Toute l’arborescence.  
3. Navigation : clic simple dans le menu latéral, double-clic pour ouvrir un dossier ou une photo.  
4. Actualisation : re-scanner uniquement le dossier affiché (ou tout le catalogue si dans « Galerie »).  
5. Le « X » à côté d'un dossier suivi le retire du catalogue (aucun fichier supprimé du pc).  
6. Le bouton « Détails » affiche ou masque les détails de chaque fichier.   
7. La colonne de droite dans Timeline permet de naviguer plus rapidement.  
8. Sélection de la langue à droite (Français ou Anglais)

## Structure de l’application  
   
```
NViewer/
├─ src/
│  ├─ index.html              ← Full UI (HTML/CSS/JS)
│  └─ lang/                   ← One file per language (fr.js, en.js…)
└─ src-tauri/
   ├─ Cargo.toml              ← Rust dependencies
   ├─ build.rs                ← Tauri build script
   ├─ tauri.conf.json         ← Window and bundle configuration
   ├─ capabilities/
   │  └─ default.json         ← Tauri permissions (core:default)
   ├─ icons/                  ← App icons (generated via `cargo tauri icon`)
   └─ src/
      └─ main.rs              ← Rust backend engine (Tauri commands)
```
   
## Détails   
   
### src-tauri/src/main.rs 
Toute la logique système, exposée à l'interface via des commandes Tauri :  
   
| Commande | Rôle |
| :--- | :--- |
| `pick_folder` | Boîte de dialogue native de sélection de dossier |  
| `scan_root` | Scan récursif d'un dossier : renvoie des pointeurs (chemin, sous-dossier, taille, date EXIF) — aucune copie |  
| `ensure_thumbs` | Miniatures 320 px mises en cache disque, génération parallèle (rayon) sur tous les cœurs |  
| `load_image` | Lecture d'une photo à la demande, flux binaire direct |  
| `show_in_folder` | Révèle le fichier dans l'explorateur système |  
| `get_catalog` / `save_catalog` | Lecture/écriture du catalogue (simple JSON listant les dossiers suivis) |  
| `get_entries_cache / save_entries_cache` | Cache des résultats de scan par dossier : démarrage instantané, sans ré-analyse |  

**Détails techniques notables :**
- Parseur EXIF intégré (~120 lignes, zéro dépendance) : lit `DateTimeOriginal` depuis l'en-tête JPEG/TIFF — seuls les 256 premiers Ko sont lus.  
- Miniatures identifiées par hachage (chemin + taille + date) : le cache se régénère automatiquement si une photo change.  
- Commandes asynchrones (`spawn_blocking` + rayon) : l'interface reste fluide pendant l'indexation.  
   
## src/index.html — Interface  
Un fichier unique auto-contenu (HTML + CSS + JavaScript, sans framework ni build). Communique avec le moteur via `window.__TAURI__.core.invoke`. Contient : la grille de tuiles, l'arbre latéral, la timeline avec sommaire, la visionneuse (zoom/déplacement, plein écran), et les réglages persistés (localStorage). Le menu contextuel (clic droit) est désactivé.  
   
### Fichiers de configuration  
- Cargo.toml : dépendances minimales — `tauri`, `serde`/`serde_json`, `walkdir` (scan), `rfd` (boîte de dialogue), `image` (miniatures), `base64`, `rayon` (parallélisme)  
- tauri.conf.json : fenêtre 1280×820, identifiant `Nviewer`, bundle NSIS (installateur Windows)  
   
### Données stockées  
   
| Donnée | Emplacement | Contenu |  
| :--- | :--- | :--- |
| Catalogue | `%APPDATA%\catcow.nviewer\catalog.json` | Liste des dossiers suivis (quelques octets) |  
| Miniatures | `%APPDATA%\catcow.nviewer\thumbs\` | Cache JPEG régénérable, peut être supprimé sans risque |  
| Cache du scan | `%APPDATA%\fr.catcow.nviewer\cache.json` | Résultats du dernier scan (démarrage instantané) |  

** Les photos restent à leur emplacement d'origine, elles ne sont ni copiées ni modifiées ** 
   
### Compilation  
Pré-requis : Installer [Rust] (https://rustup.rs) puis taper la commande suivante dans un terminal pour installer le CLI Tauri
```bash
cargo install tauri-cli --version "^2"
```

Commandes :
cargo tauri icon image.png   # génère les icônes depuis n'importe quel PNG carré  
cargo tauri dev              # tester l’application  
cargo tauri build            # exécutable + installateur dans « src-tauri/target/release/ »  

Prérequis d'exécution : WebView2 (inclus dans Windows 10/11).   
   
### Limites connues  
   
- La « taille réelle » du double-clic correspond aux pixels de l'image, sans correction DPI.  
-La génération des miniatures peut prendre un peu de temps.  

**Je ne suis pas développeur, cette application a été créée avec l'aide de Mistral Vibe.**
   
## Licence   
GPL-3.0
