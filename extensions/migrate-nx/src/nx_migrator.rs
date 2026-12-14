use crate::nx_json::*;
use crate::nx_project_json::*;
use extension_common::migrator::*;
use extism_pdk::debug;
use moon_common::Id;
use moon_config::EnvMap;
use moon_config::{
    FilePath, GlobInput, GlobPath, Input, LayerType, OneOrMany, Output, PartialProjectDependsOn,
    PartialProjectMetadataConfig, PartialTaskArgs, PartialTaskConfig, PartialTaskDependency,
    PartialTaskDependencyConfig, PartialTaskOptionEnvFile, PartialTaskOptionsConfig,
    PartialVcsConfig, PartialWorkspaceProjects, TaskDependencyType, TaskOptionCache,
    TaskOptionRunInCI,
};
use moon_pdk::{AnyResult, map_miette_error};
use moon_pdk_api::MoonContext;
use moon_target::Target;
use rustc_hash::{FxHashMap, FxHashSet};
use starbase_utils::json::JsonValue;
use std::collections::BTreeMap;
use std::str::FromStr;

const SPREAD: &str = "...";

pub struct NxMigrator {
    pub executor_defaults: FxHashMap<String, NxTargetOptions>,
    pub inner: Migrator,
    pub package_manager: String,
}

impl NxMigrator {
    pub fn new(context: &MoonContext, bun: bool) -> AnyResult<Self> {
        let mut migrator = Migrator::new(&context.workspace_root)?;

        if bun {
            migrator.toolchain = Id::raw("bun");
        }

        Ok(Self {
            executor_defaults: FxHashMap::default(),
            package_manager: migrator.detect_package_manager(),
            inner: migrator,
        })
    }

    pub fn use_default_settings(&mut self) -> AnyResult<()> {
        let tasks_config = self.inner.load_tasks_platform_config()?;

        if tasks_config.file_groups.is_none() {
            let file_groups = tasks_config.file_groups.get_or_insert(FxHashMap::default());

            if !file_groups.contains_key("default") {
                file_groups.insert(Id::raw("default"), vec![Input::parse("**/*")?]);
            }

            if !file_groups.contains_key("production") {
                file_groups.insert(Id::raw("production"), vec![]);
            }

            if !file_groups.contains_key("sharedGlobals") {
                file_groups.insert(Id::raw("sharedGlobals"), vec![]);
            }
        }

        let workspace_config = self.inner.load_workspace_config()?;

        if workspace_config.projects.is_none() {
            workspace_config.projects = Some(PartialWorkspaceProjects::Globs(vec![
                "apps/*".into(),
                "packages/*".into(),
            ]));
        }

        Ok(())
    }

    // Continuous tasks never exit, so dependents can only wait for them to start
    pub fn wait_for_continuous_deps(&mut self) -> AnyResult<()> {
        let mut continuous = FxHashSet::default();

        for tasks in self
            .inner
            .tasks_configs
            .values()
            .filter_map(|config| config.tasks.as_ref())
            .chain(
                self.inner
                    .project_configs
                    .values()
                    .filter_map(|config| config.tasks.as_ref()),
            )
        {
            for (id, task) in tasks {
                if task.options.as_ref().and_then(|options| options.persistent) == Some(true) {
                    continuous.insert(id.to_string());
                }
            }
        }

        for tasks in self
            .inner
            .tasks_configs
            .values_mut()
            .filter_map(|config| config.tasks.as_mut())
            .chain(
                self.inner
                    .project_configs
                    .values_mut()
                    .filter_map(|config| config.tasks.as_mut()),
            )
        {
            for dep in tasks
                .values_mut()
                .flat_map(|task| task.deps.iter_mut().flatten())
            {
                if let PartialTaskDependency::Target(target) = dep
                    && continuous.contains(target.get_task_id().map_err(map_miette_error)?)
                {
                    *dep = create_wait_dep(target.clone());
                }
            }
        }

        Ok(())
    }

    pub fn migrate_root_config(&mut self, nx_json: NxJson) -> AnyResult<()> {
        if let Some(default_branch) = nx_json
            .default_base
            .or_else(|| nx_json.affected.and_then(|aff| aff.default_base))
        {
            self.inner
                .load_workspace_config()?
                .vcs
                .get_or_insert(PartialVcsConfig::default())
                .default_branch = Some(default_branch);
        }

        if let Some(named_inputs) = nx_json.named_inputs
            && !named_inputs.is_empty()
        {
            let file_groups = self
                .inner
                .load_tasks_platform_config()?
                .file_groups
                .get_or_insert(FxHashMap::default());

            for (name, raw_inputs) in named_inputs {
                let group = migrate_inputs(&raw_inputs, true)?;

                if !group.is_empty() {
                    file_groups.insert(create_id(name)?, group);
                }
            }
        }

        if let Some(target_defaults) = nx_json.target_defaults {
            for (key, defaults) in target_defaults {
                let Some(target_config) = defaults.resolve() else {
                    continue;
                };

                // Applied to project targets that use the executor
                if is_executor(&key) {
                    self.executor_defaults.insert(key, target_config);
                    continue;
                }

                // Globs match targets inferred by plugins (task atomizer)
                if key.contains('*') {
                    continue;
                }

                let task = migrate_task(&target_config, &self.package_manager)?;

                self.inner
                    .load_tasks_platform_config()?
                    .tasks
                    .get_or_insert(BTreeMap::default())
                    .insert(create_id(key)?, task);
            }
        }

        if let Some(layout) = nx_json.workspace_layout {
            let workspace_config = self.inner.load_workspace_config()?;

            if workspace_config.projects.is_none() {
                workspace_config.projects = Some(PartialWorkspaceProjects::Globs(vec![
                    format!("{}/*", layout.apps_dir.unwrap_or("apps".into())),
                    format!("{}/*", layout.libs_dir.unwrap_or("libs".into())),
                ]));
            }
        }

        Ok(())
    }

    pub fn migrate_workspace_config(&mut self, workspace_json: NxWorkspaceJson) -> AnyResult<()> {
        let mut projects = FxHashMap::default();

        for (id, source) in workspace_json.projects {
            projects.insert(create_id(id)?, source);
        }

        if !projects.is_empty() {
            self.inner.load_workspace_config()?.projects =
                Some(PartialWorkspaceProjects::Sources(projects));
        }

        Ok(())
    }

    pub fn migrate_project_config(
        &mut self,
        project_source: &str,
        project_json: NxProjectJson,
    ) -> AnyResult<()> {
        let config = self.inner.load_project_config(project_source)?;

        if let Some(name) = project_json.name {
            config.id = Some(create_id(name)?);
        }

        if let Some(implicit_dependencies) = project_json.implicit_dependencies
            && !implicit_dependencies.is_empty()
        {
            let depends_on = config.depends_on.get_or_insert(vec![]);

            for dep in implicit_dependencies {
                depends_on.push(PartialProjectDependsOn::String(create_id(dep)?));
            }
        }

        if let Some(named_inputs) = project_json.named_inputs
            && !named_inputs.is_empty()
        {
            let file_groups = config.file_groups.get_or_insert(FxHashMap::default());

            for (name, raw_inputs) in named_inputs {
                let group = migrate_inputs(&raw_inputs, true)?;

                if !group.is_empty() {
                    file_groups.insert(create_id(name)?, group);
                }
            }
        }

        if let Some(project_type) = project_json.project_type {
            if project_type == "library" || project_type == "lib" {
                config.layer = Some(LayerType::Library);
            } else if project_type == "application" || project_type == "app" {
                config.layer = Some(LayerType::Application);
            }
        }

        if let Some(raw_tags) = project_json.tags {
            let tags = config.tags.get_or_insert(vec![]);

            for tag in raw_tags {
                tags.push(create_id(tag)?);
            }
        }

        if let Some(targets) = project_json.targets {
            let tasks = config.tasks.get_or_insert(BTreeMap::default());

            for (name, mut target) in targets {
                let task_id = create_id(name)?;

                if let Some(defaults) = target
                    .executor
                    .as_ref()
                    .and_then(|executor| self.executor_defaults.get(executor))
                {
                    target.inherit(defaults);
                }

                tasks.insert(
                    task_id.clone(),
                    migrate_task(&target, &self.package_manager)?,
                );

                // https://nx.dev/concepts/executors-and-configurations#use-task-configurations
                if let Some(configurations) = target.configurations {
                    for (config_name, config_options) in configurations {
                        let NxTargetConfiguration::Options(config_options) = config_options else {
                            continue;
                        };

                        tasks.insert(
                            create_id(format!("{task_id}.{config_name}"))?,
                            PartialTaskConfig {
                                extends: Some(task_id.clone()),
                                args: Some(PartialTaskArgs::List(migrate_options_to_args(
                                    &config_options,
                                ))),
                                ..Default::default()
                            },
                        );
                    }
                }
            }
        }

        if let Some(metadata) = project_json.metadata {
            config
                .project
                .get_or_insert(PartialProjectMetadataConfig::default())
                .metadata
                .get_or_insert(Default::default())
                .extend(metadata);
        }

        Ok(())
    }

    pub fn migrate_project_package_config(
        &mut self,
        project_source: &str,
        nx_package_json: PackageJsonWithNx,
    ) -> AnyResult<()> {
        if let Some(nx) = nx_package_json.nx {
            self.migrate_project_config(project_source, nx)?;
        }

        Ok(())
    }
}

// Executors are in the format of `package:executor`
fn is_executor(value: &str) -> bool {
    value.split_once(':').is_some_and(|(package, _)| {
        package == "nx" || package.starts_with('@') || package.contains('/')
    })
}

fn is_path_or_glob(value: &str) -> bool {
    (value.contains('/')
        || value.contains('*')
        || value.contains('.')
        || value.contains('{')
        || value.starts_with('!'))
        && !value.starts_with("http")
        && !value.contains(' ')
}

fn replace_tokens(value: &str, for_sources: bool) -> String {
    let mut result = value.replace("{projectName}", "$project");

    if for_sources {
        if result.starts_with("!{projectRoot}/") {
            result = result.replacen("!{projectRoot}/", "!", 1);
        }

        if result.starts_with("{projectRoot}/") {
            result = result.replacen("{projectRoot}/", "", 1);
        }
    }

    result = result.replace("{projectRoot}", "$projectRoot");

    if for_sources {
        if result.starts_with("!{workspaceRoot}/") {
            result = result.replacen("!{workspaceRoot}/", "!/", 1);
        }

        if result.starts_with("{workspaceRoot}/") {
            result = result.replacen("{workspaceRoot}/", "/", 1);
        }
    }

    result = result.replace("{workspaceRoot}", "$workspaceRoot");

    result
}

fn migrate_inputs(raw_inputs: &[NxInput], for_file_groups: bool) -> AnyResult<Vec<Input>> {
    let mut inputs = vec![];

    for input in raw_inputs {
        match input {
            NxInput::Dep { .. } => {
                // Not supported
            }
            NxInput::DepOutput { .. } => {
                // Not supported
            }
            NxInput::External { .. } => {
                // Not supported, moon parses lockfiles automatically
            }
            NxInput::Env { env } => {
                inputs.push(Input::EnvVar(env.to_owned()));
            }
            NxInput::Fileset {
                dependencies,
                fileset,
            } => {
                // Files from dependencies are not supported
                if *dependencies != Some(true) {
                    inputs.push(Input::parse(replace_tokens(fileset, true))?);
                }
            }
            NxInput::Json { json } => {
                // Field filtering is not supported, so use the entire file
                inputs.push(Input::parse(replace_tokens(json, true))?);
            }
            NxInput::Runtime { .. } => {
                // Not supported, moon includes tool version automatically
            }
            NxInput::WorkingDirectory { .. } => {
                // Not supported
            }
            NxInput::Unknown(value) => {
                debug!("Skipping the input {value}, as it's an unknown kind");
            }
            NxInput::Source(source) => {
                // Spread token, moon merges inherited inputs by default
                if source == SPREAD {
                    continue;
                }

                // File path or glob
                if is_path_or_glob(source) {
                    let path = replace_tokens(source, true);

                    if path.contains('?') {
                        inputs.push(Input::Glob(GlobInput {
                            glob: GlobPath(path.into()),
                            ..Default::default()
                        }));
                    } else {
                        inputs.push(Input::parse(path)?);
                    }
                }
                // Named input
                else if !source.starts_with('^') && !for_file_groups {
                    inputs.push(Input::TokenFunc(format!("@group({source})")));
                }
            }
        };
    }

    Ok(inputs)
}

fn convert_value_to_string_without_quotes(value: &JsonValue) -> String {
    value
        .to_string()
        .trim_start_matches('"')
        .trim_end_matches('"')
        .to_owned()
}

// We'll parse these arguments back into an object using `yargs-parser`:
// https://www.npmjs.com/package/yargs-parser
fn migrate_options_to_args(options: &FxHashMap<String, JsonValue>) -> Vec<String> {
    let mut args = vec![];

    // Sorted, as the map's order changes with the hasher's version
    let mut options = options.iter().collect::<Vec<_>>();
    options.sort_by_key(|(key, _)| *key);

    for (key, value) in options {
        if key == SPREAD || matches!(value, JsonValue::Null) {
            continue;
        }

        match value {
            JsonValue::Bool(value) => {
                if *value {
                    args.push(format!("--{key}"));
                } else {
                    args.push(format!("--no-{key}"));
                }
            }
            JsonValue::String(value) => {
                args.push(format!("--{key}"));

                // All Nx options are workspace relative, not project relative,
                // so let's prepend with a token to ensure that it works!
                let value = replace_tokens(value, false);

                args.push(if is_path_or_glob(&value) && !value.starts_with('$') {
                    format!("$workspaceRoot/{}", value.trim_start_matches('/'))
                } else {
                    value
                });
            }
            inner => {
                args.push(format!("--{key}"));
                args.push(convert_value_to_string_without_quotes(inner));
            }
        }
    }

    args
}

fn inject_args_into_task(nx_target: &NxTargetOptions, config: &mut PartialTaskConfig) {
    // This is a bit complicated, since moon doesn't have a concept of arbitrary
    // options, but in Nx, options can also be passed as command line args,
    // so let's replicate that and hope it works correctly!
    if let Some(options) = &nx_target.options {
        let args = migrate_options_to_args(options);

        if !args.is_empty() {
            config.args = Some(PartialTaskArgs::List(args));
        }
    }
}

// https://nx.dev/nx-api/nx/executors/noop
fn migrate_noop_task(nx_target: &NxTargetOptions) -> AnyResult<PartialTaskConfig> {
    let mut config = PartialTaskConfig {
        command: Some(PartialTaskArgs::String("noop".into())),
        ..Default::default()
    };

    inject_args_into_task(nx_target, &mut config);

    Ok(config)
}

// https://nx.dev/nx-api/nx/executors/run-commands
fn migrate_run_commands_task(nx_target: &NxTargetOptions) -> AnyResult<PartialTaskConfig> {
    let mut config = PartialTaskConfig {
        toolchains: Some(OneOrMany::One(Id::raw("system"))),
        ..Default::default()
    };

    // https://nx.dev/nx-api/nx/executors/run-commands#options
    if let Some(options) = &nx_target.options {
        if let Some(JsonValue::String(command)) = options.get("command") {
            config.command = Some(PartialTaskArgs::String(command.to_owned()));
        } else if let Some(JsonValue::Array(commands)) = options.get("commands") {
            config.command = Some(PartialTaskArgs::String(
                commands
                    .iter()
                    .map(convert_value_to_string_without_quotes)
                    .collect::<Vec<_>>()
                    .join(" && "),
            ));
        }

        if let Some(JsonValue::String(cwd)) = options.get("cwd") {
            config
                .env
                .get_or_insert(EnvMap::default())
                .insert("CWD".into(), Some(cwd.to_owned()));
        }

        if let Some(JsonValue::Object(envs)) = options.get("env") {
            let env = config.env.get_or_insert(EnvMap::default());

            for (key, value) in envs {
                if key == SPREAD {
                    continue;
                }

                env.insert(
                    key.to_owned(),
                    Some(convert_value_to_string_without_quotes(value)),
                );
            }
        }

        if let Some(JsonValue::String(env_file)) = options.get("envFile") {
            config
                .options
                .get_or_insert(PartialTaskOptionsConfig::default())
                .env_file = Some(PartialTaskOptionEnvFile::File(FilePath::from_str(
                env_file,
            )?));
        }
    }

    if config.command.is_none() {
        config.command = Some(PartialTaskArgs::String("noop".into()));
    }

    Ok(config)
}

// https://nx.dev/nx-api/nx/executors/run-script
fn migrate_run_script_task(
    nx_target: &NxTargetOptions,
    package_manager: &str,
) -> AnyResult<PartialTaskConfig> {
    let mut config = PartialTaskConfig::default();

    if let Some(options) = &nx_target.options
        && let Some(JsonValue::String(script)) = options.get("script")
    {
        config.command = Some(PartialTaskArgs::String(format!(
            "{package_manager} run {script}"
        )));
    }

    Ok(config)
}

fn migrate_task(
    nx_target: &NxTargetOptions,
    package_manager: &str,
) -> AnyResult<PartialTaskConfig> {
    let mut inject_args = false;

    let mut config = if let Some(executor) = &nx_target.executor {
        if executor == "nx:noop" {
            migrate_noop_task(nx_target)?
        } else if executor == "nx:run-commands" {
            migrate_run_commands_task(nx_target)?
        } else if executor == "nx:run-script" {
            migrate_run_script_task(nx_target, package_manager)?
        } else {
            let mut parts = executor.splitn(2, ':');
            let mut package = parts.next().unwrap_or_default();
            let target = parts.next().unwrap_or_default();

            if let Some(index) = package.find('/') {
                package = &package[index + 1..];
            }

            inject_args = true;

            PartialTaskConfig {
                command: Some(PartialTaskArgs::String(if package == target {
                    target.to_owned()
                } else {
                    format!("{package} {target}")
                })),
                ..Default::default()
            }
        }
    } else {
        let mut config = PartialTaskConfig::default();

        if let Some(command) = &nx_target.command {
            config.command = Some(PartialTaskArgs::String(command.to_owned()));
        }

        inject_args = true;
        config
    };

    // Arguments
    if inject_args {
        inject_args_into_task(nx_target, &mut config);
    }

    // Description
    config.description = nx_target
        .metadata
        .as_ref()
        .and_then(|metadata| metadata.description.clone());

    // Dependencies
    // - https://nx.dev/reference/project-configuration#dependson
    if let Some(depends_on) = &nx_target.depends_on {
        let mut deps = vec![];

        for dep in depends_on {
            match dep {
                NxDependsOn::Object {
                    dependencies,
                    target,
                    projects,
                    wait_for,
                    ..
                } => {
                    if is_target_pattern(target) {
                        continue;
                    }

                    let mut targets = vec![];

                    if let Some(projects) = projects {
                        match projects {
                            StringOrList::List(ids) => {
                                for id in ids {
                                    targets.push(create_target(create_id(id)?.as_str(), target)?);
                                }
                            }
                            StringOrList::String(scope) => {
                                targets.push(match scope.as_str() {
                                    "self" | "{self}" => create_target("~", target)?,
                                    "dependencies" | "{dependencies}" => {
                                        create_target("^", target)?
                                    }
                                    id => create_target(create_id(id)?.as_str(), target)?,
                                });
                            }
                        };
                    } else if let Some(dependencies) = dependencies {
                        if *dependencies {
                            targets.push(create_target("^", target)?);
                        }
                    } else {
                        targets.push(create_target("~", target)?);
                    }

                    for target in targets {
                        deps.push(if wait_for.is_some() {
                            create_wait_dep(target)
                        } else {
                            PartialTaskDependency::Target(target)
                        });
                    }
                }
                NxDependsOn::String(target) => {
                    if is_target_pattern(target) {
                        continue;
                    }

                    deps.push(PartialTaskDependency::Target(
                        if let Some(target) = target.strip_prefix('^') {
                            create_target("^", target)?
                        } else {
                            create_target("~", target)?
                        },
                    ));
                }
            };
        }

        if !deps.is_empty() {
            config.deps = Some(deps);
        }
    }

    // Inputs
    // - https://nx.dev/recipes/running-tasks/configure-inputs
    // - https://nx.dev/reference/inputs
    let mut inputs = vec![];

    if let Some(raw_inputs) = &nx_target.inputs {
        inputs.extend(migrate_inputs(raw_inputs, false)?);
    }

    if !inputs.is_empty() {
        config.inputs = Some(inputs);
    }

    // Outputs
    // - https://nx.dev/recipes/running-tasks/configure-outputs
    if let Some(raw_outputs) = &nx_target.outputs {
        let mut outputs = vec![];

        for output in raw_outputs {
            if output != SPREAD {
                outputs.push(Output::parse(replace_tokens(output, true))?);
            }
        }

        if !outputs.is_empty() {
            config.outputs = Some(outputs);
        }
    }

    if let Some(cache) = nx_target.cache {
        config
            .options
            .get_or_insert(PartialTaskOptionsConfig::default())
            .cache = Some(TaskOptionCache::Enabled(cache));
    }

    // Only runs in CI for the tasks that depend on it, like in Nx
    if nx_target.continuous == Some(true) {
        let options = config
            .options
            .get_or_insert(PartialTaskOptionsConfig::default());

        options.persistent = Some(true);
        options.run_in_ci = Some(TaskOptionRunInCI::Enabled(true));
    }

    Ok(config)
}

// Wildcards and the spread token are not supported
fn is_target_pattern(target: &str) -> bool {
    target == SPREAD || target.contains('*')
}

fn create_target(scope: &str, task: &str) -> AnyResult<Target> {
    Target::parse(format!("{scope}:{}", create_id(task)?).as_str()).map_err(map_miette_error)
}

fn create_wait_dep(target: Target) -> PartialTaskDependency {
    PartialTaskDependency::Object(PartialTaskDependencyConfig {
        target: Some(target),
        type_of: Some(TaskDependencyType::Wait),
        ..Default::default()
    })
}
