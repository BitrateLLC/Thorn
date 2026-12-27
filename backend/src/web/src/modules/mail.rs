//! Mail management (邮件管理): the texts of the panel's mails, mails to many users, and a log
//! of everything sent. How a message reaches the SMTP server is `notify::mailer`'s business.
pub mod campaigns;
pub mod contracts;
pub mod controller;
pub mod outbox;
pub mod render;
pub mod repositories;
pub mod subscribers;
pub mod templates;
pub mod worker;
