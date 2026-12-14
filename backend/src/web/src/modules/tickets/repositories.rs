use crate::shared::errors::{AppError, AppResult};
use chrono::Utc;
use thorn_data::{SqlRow, SqlValue, SqliteConnection};

#[derive(Debug, Clone)]
pub struct TicketEntity {
    pub id: i64,
    pub user_id: i64,
    pub username: String,
    pub display_name: String,
    pub email: String,
    pub subject: String,
    pub status: String,
    pub message_count: i64,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone)]
pub struct TicketMessageEntity {
    pub id: i64,
    pub is_staff: bool,
    pub author: String,
    pub body: String,
    pub created_at: i64,
}

#[derive(Clone)]
pub struct TicketRepository {
    conn: SqliteConnection,
}

const TICKET_COLUMNS: &str =
    "t.id, t.user_id, u.username, u.display_name, u.email, t.subject, t.status,
    (SELECT COUNT(*) FROM ticket_messages m WHERE m.ticket_id = t.id), t.created_at, t.updated_at";

fn row_to_ticket(r: SqlRow) -> AppResult<TicketEntity> {
    Ok(TicketEntity {
        id: r.get_i64(0).map_err(AppError::internal)?,
        user_id: r.get_i64(1).map_err(AppError::internal)?,
        username: r.get_string(2).map_err(AppError::internal)?,
        display_name: r.get_string(3).map_err(AppError::internal)?,
        email: r.get_string(4).map_err(AppError::internal)?,
        subject: r.get_string(5).map_err(AppError::internal)?,
        status: r.get_string(6).map_err(AppError::internal)?,
        message_count: r.get_i64(7).map_err(AppError::internal)?,
        created_at: r.get_i64(8).map_err(AppError::internal)?,
        updated_at: r.get_i64(9).map_err(AppError::internal)?,
    })
}

impl TicketRepository {
    pub fn new(conn: SqliteConnection) -> Self {
        Self { conn }
    }

    /// Newest activity first; optionally only one user's tickets or one status.
    pub fn list(&self, user_id: Option<i64>, status: Option<&str>) -> AppResult<Vec<TicketEntity>> {
        let rows = self
            .conn
            .query(
                &format!(
                    "SELECT {TICKET_COLUMNS}
                     FROM tickets t JOIN users u ON u.id = t.user_id
                     WHERE (?1 IS NULL OR t.user_id = ?1) AND (?2 IS NULL OR t.status = ?2)
                     ORDER BY t.updated_at DESC, t.id DESC
                     LIMIT 500"
                ),
                &[SqlValue::from(user_id), SqlValue::from(status)],
            )
            .map_err(AppError::internal)?;
        rows.into_iter().map(row_to_ticket).collect()
    }

    pub fn get(&self, id: i64) -> AppResult<Option<TicketEntity>> {
        let row = self
            .conn
            .query_one(
                &format!(
                    "SELECT {TICKET_COLUMNS}
                     FROM tickets t JOIN users u ON u.id = t.user_id
                     WHERE t.id = ?1"
                ),
                &[SqlValue::from(id)],
            )
            .map_err(AppError::internal)?;
        row.map(row_to_ticket).transpose()
    }

    pub fn messages(&self, ticket_id: i64) -> AppResult<Vec<TicketMessageEntity>> {
        let rows = self
            .conn
            .query(
                "SELECT m.id, m.is_staff,
                        COALESCE(NULLIF(TRIM(u.display_name), ''), u.username, ''),
                        m.body, m.created_at
                 FROM ticket_messages m LEFT JOIN users u ON u.id = m.author_id
                 WHERE m.ticket_id = ?1
                 ORDER BY m.id ASC",
                &[SqlValue::from(ticket_id)],
            )
            .map_err(AppError::internal)?;
        rows.into_iter()
            .map(|r| {
                Ok(TicketMessageEntity {
                    id: r.get_i64(0).map_err(AppError::internal)?,
                    is_staff: r.get_i64(1).map_err(AppError::internal)? != 0,
                    author: r.get_string(2).map_err(AppError::internal)?,
                    body: r.get_string(3).map_err(AppError::internal)?,
                    created_at: r.get_i64(4).map_err(AppError::internal)?,
                })
            })
            .collect()
    }

    pub fn count_unclosed_by(&self, user_id: i64) -> AppResult<i64> {
        let row = self
            .conn
            .query_one(
                "SELECT COUNT(*) FROM tickets WHERE user_id = ?1 AND status <> 'closed'",
                &[SqlValue::from(user_id)],
            )
            .map_err(AppError::internal)?;
        Ok(row.map(|r| r.get_i64(0).unwrap_or(0)).unwrap_or(0))
    }

    /// Tickets waiting for staff.
    pub fn count_open(&self) -> AppResult<u64> {
        let row = self
            .conn
            .query_one("SELECT COUNT(*) FROM tickets WHERE status = 'open'", &[])
            .map_err(AppError::internal)?;
        Ok(row.map(|r| r.get_i64(0).unwrap_or(0)).unwrap_or(0).max(0) as u64)
    }

    /// Creates a ticket with its first message.
    pub fn create(&self, user_id: i64, subject: &str, body: &str) -> AppResult<i64> {
        let now = Utc::now().timestamp();
        self.conn
            .transaction(|tx| {
                let (_, id) = tx.execute(
                    "INSERT INTO tickets (user_id, subject, status, created_at, updated_at)
                     VALUES (?1, ?2, 'open', ?3, ?3)",
                    &[
                        SqlValue::from(user_id),
                        SqlValue::from(subject),
                        SqlValue::from(now),
                    ],
                )?;
                tx.execute(
                    "INSERT INTO ticket_messages (ticket_id, author_id, is_staff, body, created_at)
                     VALUES (?1, ?2, 0, ?3, ?4)",
                    &[
                        SqlValue::from(id),
                        SqlValue::from(user_id),
                        SqlValue::from(body),
                        SqlValue::from(now),
                    ],
                )?;
                Ok(id)
            })
            .map_err(AppError::internal)
    }

    /// Adds a message and moves the ticket to `status`.
    pub fn reply(
        &self,
        ticket_id: i64,
        author_id: i64,
        is_staff: bool,
        body: &str,
        status: &str,
    ) -> AppResult<()> {
        let now = Utc::now().timestamp();
        self.conn
            .transaction(|tx| {
                tx.execute(
                    "INSERT INTO ticket_messages (ticket_id, author_id, is_staff, body, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    &[
                        SqlValue::from(ticket_id),
                        SqlValue::from(author_id),
                        SqlValue::from(is_staff),
                        SqlValue::from(body),
                        SqlValue::from(now),
                    ],
                )?;
                tx.execute(
                    "UPDATE tickets SET status = ?1, updated_at = ?2 WHERE id = ?3",
                    &[
                        SqlValue::from(status),
                        SqlValue::from(now),
                        SqlValue::from(ticket_id),
                    ],
                )?;
                Ok(())
            })
            .map_err(AppError::internal)
    }

    pub fn set_status(&self, ticket_id: i64, status: &str) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE tickets SET status = ?1, updated_at = ?2 WHERE id = ?3",
                &[
                    SqlValue::from(status),
                    SqlValue::from(Utc::now().timestamp()),
                    SqlValue::from(ticket_id),
                ],
            )
            .map_err(AppError::internal)?;
        Ok(())
    }

    pub fn delete(&self, ticket_id: i64) -> AppResult<bool> {
        let changed = self
            .conn
            .execute(
                "DELETE FROM tickets WHERE id = ?1",
                &[SqlValue::from(ticket_id)],
            )
            .map_err(AppError::internal)?;
        Ok(changed.0 > 0)
    }
}
