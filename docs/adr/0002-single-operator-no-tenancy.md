# Single operator, no accounts or tenancy

The tool serves exactly one **Operator** running it on their own server. There are no user accounts, roles, billing, or per-tenant isolation; access is protected by a single shared credential at the edge. Building multi-tenancy now would roughly double the surface area (auth, quotas, data isolation, payments) for a SaaS that may never exist. If that changes, adding tenancy is a deliberate migration, not something to bolt on incrementally.
