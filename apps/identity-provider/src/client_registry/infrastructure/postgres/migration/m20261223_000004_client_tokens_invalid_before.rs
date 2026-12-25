//! `clients.tokens_invalid_before`: instante hasta el que los tokens del
//! cliente quedan revocados por una suspensión (BR-012 de `authorization`).

use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[derive(DeriveIden)]
enum Clients {
	Table,
	TokensInvalidBefore,
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
	async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		manager
			.alter_table(
				Table::alter()
					.table(Clients::Table)
					.add_column(
						ColumnDef::new(Clients::TokensInvalidBefore)
							.timestamp_with_time_zone()
							.null(),
					)
					.to_owned(),
			)
			.await
	}

	async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		manager
			.alter_table(
				Table::alter()
					.table(Clients::Table)
					.drop_column(Clients::TokensInvalidBefore)
					.to_owned(),
			)
			.await
	}
}
