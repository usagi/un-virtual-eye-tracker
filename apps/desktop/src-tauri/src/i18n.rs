//! UNVET Desktop i18n bridge.
//!
//! The U.N. series keeps locale TOML on the Rust side, then exposes the same
//! flattened message bundle to Svelte through Tauri commands.

use std::sync::LazyLock;

pub use un_i18n::{apply_locale, SvelteI18nBundle, UnI18nStore};

pub static UN_I18N_STORE: LazyLock<UnI18nStore> = LazyLock::new(|| {
 let mut store = UnI18nStore::new();
 store.add_locale_toml("ja-JP", include_str!("../locales/ja-JP.toml"));
 store.add_locale_toml("en-US", include_str!("../locales/en-US.toml"));
 store
});

pub fn resolve_default_locale(store: &UnI18nStore) -> String {
 un_i18n::resolve_default_locale(store, "ja-JP")
}

#[tauri::command]
pub fn i18n_get_svelte_bundle(locale: String) -> Result<SvelteI18nBundle, String> {
 UN_I18N_STORE
  .svelte_bundle(&locale)
  .ok_or_else(|| format!("i18n: locale '{locale}' is not loaded"))
}

#[tauri::command]
pub fn i18n_available_locales() -> Vec<String> {
 UN_I18N_STORE.available_locales()
}

#[tauri::command]
pub fn i18n_resolve_default_locale() -> String {
 resolve_default_locale(&UN_I18N_STORE)
}
