use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize)]
pub struct TicketView {
    pub id: i64,
    pub user_id: i64,
    pub username: String,
    pub display_name: String,
    pub subject: String,
    /// `open` (waiting for staff), `answered` (staff replied) or `closed`
    pub status: String,
    pub message_count: i64,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct TicketMessageView {
    pub id: i64,
    pub is_staff: bool,
    pub author: String,
    pub body: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct TicketDetailView {
    pub ticket: TicketView,
    pub messages: Vec<TicketMessageView>,
}

#[derive(Debug, Deserialize)]
pub struct CreateTicketReq {
    pub subject: String,
    pub body: String,
}

#[derive(Debug, Deserialize)]
pub struct ReplyTicketReq {
    pub body: String,
}

#[derive(Debug, Deserialize)]
pub struct SetTicketStatusReq {
    /// `closed`, or `open` to reopen
    pub status: String,
}

#[derive(Debug, Default, Deserialize)]
pub struct TicketListQuery {
    #[serde(default)]
    pub status: Option<String>,
}
