//! The chat engine's [`Store`] over Laravel Rust's own database layer, so chat
//! writes use the app's connection and join its open transactions.

use hibira::localchat::{Arg, Cell, Col, DbError, Dialect, Exec, Store, Timestamp, Transaction};
use laravel::db::{self, AssertSqlSafe, Connection, Driver, Query, Row};

/// The default database connection of the app.
#[derive(Clone)]
pub struct LaravelStore {
    conn: Connection,
    dialect: Dialect,
}

impl LaravelStore {
    /// The app's default connection.
    pub fn new() -> laravel::Result<Self> {
        Ok(Self::on(db::default_connection()?))
    }

    /// A named connection (`db::connection("chat")?`).
    pub fn on(conn: Connection) -> Self {
        let dialect = match conn.driver() {
            Driver::Postgres => Dialect::Postgres,
            Driver::MySql | Driver::MariaDb => Dialect::MySql,
            Driver::Sqlite => Dialect::Sqlite,
        };
        Self { conn, dialect }
    }
}

/// A connection of a [`LaravelStore`].
pub struct LaravelConn(Connection);
/// A transaction of a [`LaravelStore`].
pub struct LaravelTx(db::Transaction<'static>);

fn err(e: laravel::Error) -> DbError {
    DbError {
        unique: db::is_unique_violation(&e),
        message: e.to_string(),
    }
}

fn bind(mut q: Query<'_>, args: Vec<Arg>) -> Query<'_> {
    for a in args {
        q = match a {
            Arg::Int(v) => q.bind(v),
            Arg::Text(v) | Arg::Json(v) => q.bind(v),
            Arg::Time(v) => q.bind(v),
        };
    }
    q
}

fn decode(row: &Row, cols: &[Col]) -> Result<Vec<Cell>, DbError> {
    cols.iter()
        .enumerate()
        .map(|(i, c)| {
            Ok(match c {
                Col::Int => row
                    .try_get::<Option<i64>>(i)
                    .map_err(err)?
                    .map(Cell::Int)
                    .unwrap_or(Cell::Null),
                Col::Text => row
                    .try_get::<Option<String>>(i)
                    .map_err(err)?
                    .map(Cell::Text)
                    .unwrap_or(Cell::Null),
                Col::Time => row
                    .try_get::<Option<Timestamp>>(i)
                    .map_err(err)?
                    .map(Cell::Time)
                    .unwrap_or(Cell::Null),
                Col::Json => match row.try_get::<Option<serde_json::Value>>(i) {
                    Ok(v) => v.map(|v| Cell::Text(v.to_string())).unwrap_or(Cell::Null),
                    Err(_) => row
                        .try_get::<Option<String>>(i)
                        .map_err(err)?
                        .map(Cell::Text)
                        .unwrap_or(Cell::Null),
                },
            })
        })
        .collect()
}

impl Exec for LaravelConn {
    async fn query(
        &mut self,
        sql: String,
        args: Vec<Arg>,
        cols: &'static [Col],
    ) -> Result<Vec<Vec<Cell>>, DbError> {
        let rows = bind(self.0.query(AssertSqlSafe(sql)), args)
            .select()
            .await
            .map_err(err)?;
        rows.iter().map(|r| decode(r, cols)).collect()
    }
    async fn execute(&mut self, sql: String, args: Vec<Arg>) -> Result<u64, DbError> {
        Ok(bind(self.0.query(AssertSqlSafe(sql)), args)
            .statement()
            .await
            .map_err(err)?
            .rows_affected())
    }
}

impl Exec for LaravelTx {
    async fn query(
        &mut self,
        sql: String,
        args: Vec<Arg>,
        cols: &'static [Col],
    ) -> Result<Vec<Vec<Cell>>, DbError> {
        let rows = bind(self.0.query(AssertSqlSafe(sql)), args)
            .select()
            .await
            .map_err(err)?;
        rows.iter().map(|r| decode(r, cols)).collect()
    }
    async fn execute(&mut self, sql: String, args: Vec<Arg>) -> Result<u64, DbError> {
        Ok(bind(self.0.query(AssertSqlSafe(sql)), args)
            .statement()
            .await
            .map_err(err)?
            .rows_affected())
    }
}

impl Transaction for LaravelTx {
    async fn commit(self) -> Result<(), DbError> {
        self.0.commit().await.map_err(err)
    }
}

impl Store for LaravelStore {
    type Conn<'a> = LaravelConn;
    type Tx<'a> = LaravelTx;

    fn dialect(&self) -> Dialect {
        self.dialect
    }
    fn conn(&self) -> LaravelConn {
        LaravelConn(self.conn.clone())
    }
    async fn begin(&self) -> Result<LaravelTx, DbError> {
        self.conn.begin().await.map(LaravelTx).map_err(err)
    }
}
