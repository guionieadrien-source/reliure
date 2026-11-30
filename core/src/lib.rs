//! Cœur de Reliure : détection de la liseuse Kobo et lecture de sa base.
//! Règle n°1 : ce module ne modifie JAMAIS la liseuse (lecture seule).

pub mod backup;
pub mod eject;
pub mod epub;
pub mod restore;
pub mod kobo;
pub mod library;
pub mod meta;
