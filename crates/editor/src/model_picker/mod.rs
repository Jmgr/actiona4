use ai::{Capability, Connection, ConnectionStore, ConnectionTarget, Provider};

mod choices;
mod items;

pub use choices::{Choices, Load, uses_server};
use gpui_kit::{
    App, AppContext as _, Entity, Window,
    component::{
        searchable_list::SearchableGroup,
        select::{SearchableVec, Select, SelectState},
    },
    px,
};
pub use items::Choice;
use items::Item;
use tokio_util::sync::{CancellationToken, DropGuard};

use crate::translations::Translations;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Text,
    Image,
}

impl Kind {
    pub const fn supports(self, provider: Provider) -> bool {
        match self {
            Self::Text => provider.supports_text_generation(),
            Self::Image => provider.supports_image_generation(),
        }
    }

    pub const fn capability(self) -> Capability {
        match self {
            Self::Text => Capability::TextGeneration,
            Self::Image => Capability::ImageGeneration,
        }
    }

    pub fn resolve<'a>(
        self,
        store: &'a ConnectionStore,
        target: &ConnectionTarget,
    ) -> ai::Result<&'a Connection> {
        match self {
            Self::Text => store.resolve_for(target, Capability::TextGeneration),
            Self::Image => store.resolve_image(target),
        }
    }
}

/// Both model pickers use the refresh button to cancel an active load.
#[derive(Default)]
pub enum Refresh {
    #[default]
    Idle,
    Loading {
        _guard: DropGuard,
    },
    Failed,
}

impl Refresh {
    pub fn start(&mut self, load: Load) -> Option<CancellationToken> {
        // Replacing the guard also cancels a stale load on connection changes.
        if matches!(self, Self::Loading { .. }) && load != Load::Cached {
            *self = Self::Idle;
            return None;
        }
        let token = CancellationToken::new();
        *self = Self::Loading {
            _guard: token.clone().drop_guard(),
        };
        Some(token)
    }

    pub const fn server_button(&self) -> (&'static str, &'static str) {
        match self {
            Self::Idle => ("↻", "editor-ai-server-refresh"),
            Self::Failed => ("!", "editor-ai-server-failed"),
            Self::Loading { .. } => self.button(),
        }
    }

    pub const fn image_button(&self) -> (&'static str, &'static str) {
        match self {
            Self::Idle => ("↻", "editor-ai-image-refresh"),
            Self::Failed => ("!", "editor-ai-image-failed"),
            Self::Loading { .. } => self.button(),
        }
    }

    pub const fn button(&self) -> (&'static str, &'static str) {
        match self {
            Self::Idle => ("↻", "editor-ai-refresh"),
            Self::Loading { .. } => ("×", "editor-ai-cancel"),
            Self::Failed => ("!", "editor-ai-failed"),
        }
    }
}

pub type Picker = Entity<SelectState<SearchableVec<SearchableGroup<Item>>>>;

pub fn new(window: &mut Window, cx: &mut App) -> Picker {
    cx.new(|cx| SelectState::new(SearchableVec::new(Vec::new()), None, window, cx).searchable(true))
}

pub fn select(picker: &Picker, tr: &Translations) -> Select<SearchableVec<SearchableGroup<Item>>> {
    Select::new(picker)
        .search_placeholder(tr.text("editor-ai-search"))
        .menu_width(px(480.))
        .menu_max_h(px(420.))
}

#[cfg(test)]
mod tests {
    use super::{Load, Refresh};

    #[test]
    fn ai_refresh_button_cancels_and_retries() {
        let mut refresh = Refresh::Idle;
        assert_eq!(refresh.button(), ("↻", "editor-ai-refresh"));
        let request = refresh.start(Load::Force).unwrap();
        assert_eq!(refresh.button(), ("×", "editor-ai-cancel"));
        assert!(refresh.start(Load::Force).is_none());
        assert!(request.is_cancelled());
        assert!(matches!(refresh, Refresh::Idle));

        refresh = Refresh::Failed;
        assert_eq!(refresh.button(), ("!", "editor-ai-failed"));
        let retry = refresh.start(Load::Force).unwrap();
        assert!(!retry.is_cancelled());
        let reload = refresh.start(Load::Cached).unwrap();
        assert!(retry.is_cancelled());
        drop(refresh);
        assert!(reload.is_cancelled());
    }
}
