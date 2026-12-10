# Highstate security

Report suspected vulnerabilities in the Highstate client privately through [GitHub Security Advisories](https://github.com/highstate-io/highstate-rune/security/advisories/new). Include the affected build, platform and steps to observe the issue. Use a minimal project and redact credentials, stack secrets and private infrastructure details.

## Trust boundaries

Highstate Designer works with infrastructure projects built on Pulumi. Project files, component configuration, state and operation history can contain sensitive infrastructure details. Viewing a project must not implicitly authorize a deployment or another change to infrastructure.

The standalone web and desktop shells start without an OpenCode endpoint. OpenCode server access is limited to the opt-in desktop session tools: `--server <url>` selects an existing server and `--live` can discover or start a local service. When exposing a server for those tools, configure authentication (`OPENCODE_SERVER_PASSWORD`) and restrict its network access. Agent approval prompts are not an OS sandbox.

Report issues confined to the OpenCode server or CLI to [its maintainers](https://github.com/anomalyco/opencode/security/advisories/new). Issues in Highstate’s handling of server data, local files or permissions belong here.
