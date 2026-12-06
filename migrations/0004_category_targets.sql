CREATE TABLE category_targets (
	category_id INTEGER NOT NULL,
	user_id INTEGER NOT NULL,
	amount_minor INTEGER NOT NULL,
	CONSTRAINT pk_category_targets PRIMARY KEY (category_id),
	CONSTRAINT fk_category_targets_category_id_categories FOREIGN KEY(category_id) REFERENCES categories (id) ON DELETE CASCADE,
	CONSTRAINT fk_category_targets_user_id_users FOREIGN KEY(user_id) REFERENCES users (id) ON DELETE CASCADE
);

CREATE INDEX ix_category_targets_user_id ON category_targets (user_id);
