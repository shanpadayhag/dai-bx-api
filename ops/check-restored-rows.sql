DO $$
DECLARE
    expected_table record;
    restored_row_count bigint;
BEGIN
    IF NOT EXISTS (SELECT FROM expected_row_counts) THEN
        RAISE EXCEPTION 'there are no expected row counts';
    END IF;
    FOR expected_table IN SELECT table_name, row_count FROM expected_row_counts
    LOOP
        EXECUTE format(
            'SELECT count(*) FROM %I.%I',
            split_part(expected_table.table_name, '.', 1),
            split_part(expected_table.table_name, '.', 2)
        ) INTO restored_row_count;
        IF restored_row_count <> expected_table.row_count THEN
            RAISE EXCEPTION '% has % rows, not the % in the backup',
                expected_table.table_name, restored_row_count, expected_table.row_count;
        END IF;
    END LOOP;
END
$$;
