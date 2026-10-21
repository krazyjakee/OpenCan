use super::*;

impl SourceWorker {
    pub fn frontend_about(
        &mut self,
        source: Arc<NativeDirectory>,
        request: u64,
    ) -> Result<(), String> {
        self.start_context(move |context| {
            let document =
                crate::frontend_menu::document::load(source.as_ref(), || context.checkpoint())?;
            Ok(Inspection::FrontendAbout { document, request })
        })
    }

    pub fn frontend_menu(
        &mut self,
        source: Arc<NativeDirectory>,
        cache: Option<crate::profile_store::ContentStore>,
    ) -> Result<(), String> {
        self.start_context(move |context| {
            let (mut assets, message) =
                crate::frontend_menu::load(source.as_ref(), cache.as_ref(), || {
                    context.checkpoint()
                })?;
            assets.load_terrain_colours(&source, || context.checkpoint())?;
            Ok(Inspection::FrontendMenu {
                assets: Box::new(assets),
                message,
            })
        })
    }
}
