use super::*;
use crate::StringErr;

/// Presentation-only data/cache operations. A failed replacement never changes
/// the accepted catalog, selected installation or imported gameplay records.
#[derive(Clone, Copy, Debug)]
pub enum LanguageOperation {
    Restore,
    Import(Option<u16>),
    ClientLabels,
}

impl SourceWorker {
    pub fn frontend_language(
        &mut self,
        source: Arc<NativeDirectory>,
        root: PathBuf,
        operation: LanguageOperation,
        cache: crate::profile_store::ContentStore,
        request: u64,
    ) -> Result<(), String> {
        self.start_context(move |context| {
            let root = root.to_str().ok_or("The selected folder cannot be represented as Unicode.")?;
            context.checkpoint()?;
            let document = match operation {
                LanguageOperation::Restore => cache.load()?
                    .map(|bytes| crate::language::LanguageDocument::decode(&bytes)).transpose()?,
                LanguageOperation::Import(language) => {
                    let data = source.read("frontend.exe").string_err()?;
                    context.checkpoint()?;
                    Some(crate::language::LanguageDocument::import(&data.bytes, root, language)?)
                }
                LanguageOperation::ClientLabels => {
                    let bytes = cache.load()?.ok_or("Import a language catalog before changing its saved selection.")?;
                    let mut document = crate::language::LanguageDocument::decode(&bytes)?;
                    document.set_uses_original(false);
                    Some(document)
                }
            };
            if let Some(document) = &document {
                document.validate_root(root)?;
                if matches!(operation, LanguageOperation::Restore)
                    && source.files().any(|info| info.path.eq_ignore_ascii_case("frontend.exe")) {
                    let current = source.read("frontend.exe").string_err()?;
                    context.checkpoint()?;
                    let hash: [u8; 32] = Sha256::digest(&current.bytes).into();
                    if hash != document.source_sha256() {
                        return Err("The supplied frontend changed; reimport its language resources. Accepted text is retained.".to_owned());
                    }
                }
                if !matches!(operation, LanguageOperation::Restore) {
                    cache.save_checked(&document.encode()?, || context.checkpoint())?;
                }
            }
            context.checkpoint()?;
            Ok(Inspection::FrontendLanguage { document: document.map(Box::new), request })
        })
    }
}
