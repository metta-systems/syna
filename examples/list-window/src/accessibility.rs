use {
    super::chat::{Chat, menu::ITEMS},
    syna::{
        Command,
        a11y::Request,
        commands::{self, Status},
        l10n::tr,
        widgets::accessibility::{ListEditor, ListRequest},
    },
};

impl Chat {
    fn accessible_editor(&self) -> Option<ListEditor<'_>> {
        let session = self.session.as_ref()?;
        let state = self.semantics();
        let item = state.items.iter().find(|item| item.key == session.key)?;
        Some(ListEditor {
            key: session.key,
            serial: session.serial,
            editor: session.field.editor(),
            view: session.field.view(),
            placement: self.editor_placement()?,
            local: self.editor_local_bounds()?,
            name: self.localized(tr!(
                "Edit message {position} of {total}",
                position = item.index + 1,
                total = state.total
            )),
        })
    }

    pub(crate) fn providers(&self) -> (String, impl Iterator<Item = syna::a11y::Subtree> + use<>) {
        let list = self.list.accessibility(
            &self.ui,
            self.semantics(),
            &self.localized(tr!("Messages. Activate to toggle saved status.")),
            &self.localized(tr!("Message")),
            &self.localized(tr!("messages")),
            self.accessible_editor(),
        );
        let menu = self.menu.map(|menu| {
            self.ui.accessible_menu(
                menu.root.0,
                &self.localized(tr!("Message actions")),
                menu.buttons
                    .iter()
                    .zip(ITEMS)
                    .map(|(button, (command, name))| {
                        (
                            button.0,
                            self.localized(name()),
                            commands::status(self, button.0, &command) == Status::Enabled,
                        )
                    }),
            )
        });
        let title = self.localized(tr!("Field notes"));
        (title, core::iter::once(list).chain(menu))
    }

    #[cfg(test)]
    pub fn accessibility(&mut self, scale: f64) -> syna::accesskit::Update {
        let (title, providers) = self.providers();
        self.ui
            .accessibility(&mut self.bridge.window, &title, providers);
        self.bridge.update(scale)
    }

    pub fn dispatch_access(&mut self, request: Request) {
        if let Some(menu) = self.menu {
            if let Some(index) = self
                .ui
                .accessible_menu_action(menu.root.0, &menu.buttons, request)
            {
                self.run_command(ITEMS[index].0);
            }
        } else if let Some(command) = self
            .list
            .accessible_request(request, self.accessible_editor())
        {
            match command {
                ListRequest::List(action) => self.action(action),
                ListRequest::Context(key) => self.context_for(key),
                ListRequest::Edit(edit) => {
                    self.edit(Command::Custom(edit));
                }
            }
        }
    }
}

#[cfg(test)]
pub fn tree(chat: &mut Chat, scale: f64) -> syna::accesskit::Update {
    chat.accessibility(scale);
    chat.bridge.snapshot()
}

#[cfg(test)]
pub fn request(
    chat: &mut Chat,
    id: accesskit::NodeId,
    action: accesskit::Action,
    data: Option<accesskit::ActionData>,
) {
    if let Some(request) = chat.bridge.request(&chat.ui.world, id, action, data) {
        chat.dispatch_access(request);
    }
}

#[cfg(test)]
pub fn handle(chat: &mut Chat, id: accesskit::NodeId, action: accesskit::Action) {
    request(chat, id, action, None);
}
