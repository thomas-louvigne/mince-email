//! The action registry, single source of truth for the interfaces and the
//! profiles: every action that can be given shortcuts. The label of an action is
//! the text `action_<id>` of the translations.

/// An enum of actions with their ids, as the YAML files write them.
macro_rules! actions {
    ($(#[$doc:meta])* $name:ident { $($action:ident => $id:literal),* $(,)? }) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum $name { $($action),* }

        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$action),*];

            pub fn id(self) -> &'static str {
                match self { $(Self::$action => $id),* }
            }

            pub fn from_id(id: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|a| a.id() == id)
            }
        }
    };
}

actions! {
    /// Actions available everywhere.
    AppAction {
        Compose => "compose", Search => "search", CommandList => "command_list", Sync => "sync",
        NextAccount => "next_account", NextRegion => "next_region", PreviousRegion => "previous_region",
        NextTab => "next_tab", PreviousTab => "previous_tab",
        ToggleBeside => "toggle_beside", OpenContacts => "open_contacts", OpenSettings => "open_settings", ShowShortcuts => "show_shortcuts", NewVersion => "new_version", Close => "close", Quit => "quit",
    }
}

impl AppAction {
    /// Whether it is of no use before there is an account.
    pub fn needs_account(self) -> bool { matches!(self, AppAction::Compose | AppAction::Search | AppAction::Sync | AppAction::NextAccount) }
}

actions! {
    /// Actions on the mail being written.
    ComposeAction {
        Send => "send", SaveDraft => "save_draft", Attach => "attach", ToggleHtml => "toggle_html",
        ToggleFormat => "toggle_format", InsertImage => "insert_image", ShowCopies => "show_copies", ChooseSignature => "choose_signature", NextSender => "next_sender",
    }
}

actions! {
    /// Actions on the list of the mails and the mail read.
    MailAction {
        Next => "next_mail", Previous => "previous_mail", First => "first_mail", Last => "last_mail",
        Open => "open_mail", OpenInTab => "open_in_tab", ToggleThread => "toggle_thread",
        ScrollDown => "scroll_mail_down", ScrollUp => "scroll_mail_up",
        Reply => "reply", ReplyAll => "reply_all", Forward => "forward",
        Delete => "delete_mail", Archive => "archive", Move => "move_mail", Tag => "tag_mail", NotSpam => "not_spam", Spam => "spam", DeleteAllSpam => "delete_all_spam", EmptyTrash => "empty_trash", NewFolder => "new_folder", FolderMenu => "folder_menu",
        Select => "select_mail", SelectAll => "select_all_mails", Undo => "undo_mail",
        ToggleRead => "toggle_read", MarkRead => "mark_read", MarkUnread => "mark_unread", ToggleStar => "toggle_star",
        SaveAsFile => "save_as_file", SaveAttachments => "save_attachments", ShowInFolder => "show_in_folder", LoadImages => "load_images", AlwaysLoadImages => "always_load_images", Find => "find_mail",
    }
}

impl MailAction {
    /// Whether it only moves the cursor or the page: what was just told stays on the screen.
    pub fn only_moves(self) -> bool { matches!(self, Self::Next | Self::Previous | Self::First | Self::Last | Self::ScrollDown | Self::ScrollUp) }
}

actions! {
    /// Actions on the contacts.
    ContactAction {
        Next => "next_contact", Previous => "previous_contact", First => "first_contact", Last => "last_contact",
        Find => "find_contact", Write => "write_to_contact", New => "new_contact", Edit => "edit_contact",
        Delete => "delete_contact", ByLabel => "contacts_by_label", Import => "import_contacts", Server => "contact_server",
    }
}

actions! {
    /// Actions of the editor.
    EditorAction {
        Copy => "copy", Cut => "cut", Paste => "paste", SelectAll => "select_all", Undo => "undo", Redo => "redo",
        NewHeading => "new_heading", BeginningOfLine => "beginning_of_line", EndOfLine => "end_of_line",
        KillLine => "kill_line", KillWordForward => "kill_word_forward", KillWordBackward => "kill_word_backward",
        Yank => "yank", YankPop => "yank_pop", KillRegion => "kill_region", CopyRegion => "copy_region",
        DeleteCharForward => "delete_char_forward", TransposeChars => "transpose_chars", TransposeWords => "transpose_words",
        UpcaseWord => "upcase_word", DowncaseWord => "downcase_word", CapitalizeWord => "capitalize_word",
        UpcaseRegion => "upcase_region", DowncaseRegion => "downcase_region",
        DeleteHorizontalSpace => "delete_horizontal_space", JustOneSpace => "just_one_space",
        DeleteIndentation => "delete_indentation", ZapToChar => "zap_to_char", FillParagraph => "fill_paragraph",
        ForwardChar => "forward_char", BackwardChar => "backward_char", NextLine => "next_line", PreviousLine => "previous_line",
        ForwardWord => "forward_word", BackwardWord => "backward_word",
        BeginningOfBuffer => "beginning_of_buffer", EndOfBuffer => "end_of_buffer",
        ScrollDown => "scroll_down", ScrollUp => "scroll_up", Recenter => "recenter",
        BackwardSentence => "backward_sentence", ForwardSentence => "forward_sentence",
        BackwardParagraph => "backward_paragraph", ForwardParagraph => "forward_paragraph",
        BackwardElement => "backward_element", ForwardElement => "forward_element",
        BackToIndentation => "back_to_indentation", PreviousHeading => "previous_heading", NextHeading => "next_heading",
        BackwardHeading => "backward_heading", ForwardHeading => "forward_heading", UpHeading => "up_heading",
        SetMark => "set_mark", KeyboardQuit => "keyboard_quit",
        Find => "find", FindPrevious => "find_previous",
        TableNextCell => "table_next_cell", TablePrevCell => "table_prev_cell", GlobalCycle => "global_cycle",
        InsertLink => "insert_link", InsertDate => "insert_date", InsertInactiveDate => "insert_inactive_date",
        InsertFootnote => "insert_footnote",
        Bold => "bold", Italic => "italic", Underline => "underline", Strikethrough => "strikethrough",
        Quote => "quote", BulletList => "bullet_list", Comment => "comment",
        PromoteSubtree => "promote_subtree", DemoteSubtree => "demote_subtree",
        MoveLineUp => "move_line_up", MoveLineDown => "move_line_down",
    }
}

actions! {
    /// The commands of vi's normal and visual modes.
    ViAction {
        Left => "vi_left", Down => "vi_down", Up => "vi_up", Right => "vi_right",
        WordForward => "vi_word_forward", WordBackward => "vi_word_backward", WordEnd => "vi_word_end",
        LineStart => "vi_line_start", FirstNonBlank => "vi_first_non_blank", LineEnd => "vi_line_end",
        BufferStart => "vi_buffer_start", BufferEnd => "vi_buffer_end",
        ParagraphForward => "vi_paragraph_forward", ParagraphBackward => "vi_paragraph_backward",
        Insert => "vi_insert", InsertLineStart => "vi_insert_line_start",
        Append => "vi_append", AppendLineEnd => "vi_append_line_end",
        OpenBelow => "vi_open_below", OpenAbove => "vi_open_above",
        Delete => "vi_delete", Change => "vi_change", Yank => "vi_yank",
        DeleteChar => "vi_delete_char", DeleteToEnd => "vi_delete_to_end", ChangeToEnd => "vi_change_to_end",
        PasteAfter => "vi_paste_after", PasteBefore => "vi_paste_before", JoinLines => "vi_join_lines",
        Undo => "vi_undo", Redo => "vi_redo", Visual => "vi_visual", VisualLine => "vi_visual_line",
        Find => "vi_find", FindNext => "vi_find_next", FindPrevious => "vi_find_previous",
    }
}
