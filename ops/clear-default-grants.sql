SELECT DISTINCT format(
    'ALTER DEFAULT PRIVILEGES IN SCHEMA %s REVOKE ALL ON %s FROM %I',
    default_acl.defaclnamespace::regnamespace,
    CASE default_acl.defaclobjtype WHEN 'r' THEN 'TABLES' WHEN 'S' THEN 'SEQUENCES' ELSE 'FUNCTIONS' END,
    grantee_role.rolname
)
FROM pg_default_acl AS default_acl
CROSS JOIN LATERAL aclexplode(default_acl.defaclacl) AS object_grant
JOIN pg_roles AS grantee_role ON grantee_role.oid = object_grant.grantee
JOIN pg_namespace AS restored_schema ON restored_schema.oid = default_acl.defaclnamespace
WHERE default_acl.defaclrole = current_user::regrole
  AND restored_schema.nspname = ANY (string_to_array(:'restored_schemas', ','))
  AND default_acl.defaclobjtype IN ('r', 'S', 'f')
  AND grantee_role.rolname <> current_user
\gexec
