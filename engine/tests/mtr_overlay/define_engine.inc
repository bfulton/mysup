# MySup, for MariaDB's suite of tests that any storage engine should pass
# (mysql-test/suite/storage_engine).
# $ENGINE comes from the environment: engine/tests/mtr.py runs the suite on
# InnoDB and on MYSUP.

# A key is of integers that are never NULL.
let $default_col_opts = /*!*/;
let $default_col_indexed_opts = /*!NOT NULL*/;
let $default_tbl_opts = /*!*/;
let $default_index = /*!INDEX*/;
let $default_int_type = INT(11);
let $default_char_type = CHAR(8);
