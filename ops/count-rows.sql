SELECT format(
    'SELECT %L, count(*) FROM %I.%I',
    table_namespace.nspname || '.' || table_class.relname,
    table_namespace.nspname,
    table_class.relname
)
FROM pg_class AS table_class
JOIN pg_namespace AS table_namespace ON table_namespace.oid = table_class.relnamespace
WHERE table_namespace.nspname IN ('public', 'accounts')
  AND table_class.relkind IN ('r', 'p')
ORDER BY table_namespace.nspname, table_class.relname
\gexec
