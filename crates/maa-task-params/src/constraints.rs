//! Constraints that apply once a task has all of its parameters.

use crate::{
    BlackFlowAnimal, InfrastMode, ReclamationMode, ReclamationTheme, RoguelikeMode, RoguelikeTheme,
    StepSubtype, copilot, infrast, paradox_copilot, reclamation, roguelike, single_step,
};

pub(crate) fn infrast(p: &infrast::Plan) -> Result<(), &'static str> {
    if p.mode == Some(InfrastMode::Custom) && p.filename.is_none() {
        return Err("custom Infrast mode requires `filename`");
    }
    Ok(())
}

impl copilot::Source {
    /// Runs one battle plan from the selected stage.
    pub fn file(filename: String) -> Self {
        Self {
            filename: Some(filename),
            copilot_list: None,
        }
    }

    /// Navigates to each stage in order.
    pub fn list(entries: Vec<crate::CopilotEntry>) -> Self {
        Self {
            filename: None,
            copilot_list: Some(entries),
        }
    }
}

impl paradox_copilot::Source {
    /// Runs the specified Paradox Simulation plans in order.
    pub fn list(list: crate::ParadoxList) -> Self {
        Self {
            filename: None,
            list: Some(list),
        }
    }
}

pub(crate) fn copilot(p: &copilot::Source) -> Result<(), &'static str> {
    if p.filename.is_none() && p.copilot_list.is_none() {
        return Err("Copilot requires `filename` or `copilot_list`");
    }
    Ok(())
}

pub(crate) fn paradox_copilot(p: &paradox_copilot::Source) -> Result<(), &'static str> {
    if p.filename.is_none() && p.list.is_none() {
        return Err("ParadoxCopilot requires `filename` or `list`");
    }
    Ok(())
}

impl reclamation::Scenario {
    /// Selects the theme and mode for a Reclamation Algorithm run.
    ///
    /// # Errors
    ///
    /// Returns an error if the mode belongs to another theme.
    pub fn new(theme: ReclamationTheme, mode: ReclamationMode) -> Result<Self, &'static str> {
        let scenario = Self {
            theme: Some(theme),
            mode: Some(mode),
        };
        reclamation(&scenario)?;
        Ok(scenario)
    }
}

pub(crate) fn reclamation(p: &reclamation::Scenario) -> Result<(), &'static str> {
    let tales = p.theme.unwrap_or(ReclamationTheme::Tales) == ReclamationTheme::Tales;
    let mode = p.mode.unwrap_or(ReclamationMode::NoSave);
    if tales != matches!(mode, ReclamationMode::NoSave | ReclamationMode::InSave) {
        return Err(
            "Reclamation modes 0 and 1 require Tales, 16, 32 and 48 require RelaunchAnchor",
        );
    }
    Ok(())
}

pub(crate) fn single_step(p: &single_step::Step) -> Result<(), &'static str> {
    let (Some(_), Some(subtype)) = (p.step_type, p.subtype) else {
        return Err("SingleStep requires `type` and `subtype`");
    };
    match subtype {
        StepSubtype::Stage => {
            let name = p.details.as_ref().and_then(|d| d.get("stage_name"));
            if !name.is_some_and(|n| n.is_string()) {
                return Err("SingleStep stage requires `details.stage_name`");
            }
        }
        StepSubtype::Action if p.details.is_none() => {
            return Err("SingleStep action requires `details`");
        }
        _ => {}
    }
    Ok(())
}

impl roguelike::Scenario {
    /// Selects the theme, mode and opening conditions supported by the preset.
    /// When present, `elite_two` requests a promotion and its value determines whether to require
    /// it.
    ///
    /// # Errors
    ///
    /// Returns an error if the mode or opening conditions do not match the theme.
    pub fn new(
        theme: RoguelikeTheme,
        mode: RoguelikeMode,
        elite_two: Option<bool>,
        start_foldartal_list: Option<Vec<String>>,
    ) -> Result<Self, &'static str> {
        let scenario = Self {
            theme: Some(theme),
            mode: Some(mode),
            start_with_elite_two: elite_two.map(|_| true),
            only_start_with_elite_two: elite_two,
            start_foldartal_list,
            blackflow_start_animals: None,
            blackflow_start_rewards: None,
            blackflow_start_utopia: None,
            blackflow_start_reward_priority: None,
            find_play_time_target: None,
        };
        roguelike(&scenario)?;
        Ok(scenario)
    }
}

pub(crate) fn roguelike(p: &roguelike::Scenario) -> Result<(), &'static str> {
    use RoguelikeMode as Mode;
    use RoguelikeTheme as Theme;

    let theme = p.theme.unwrap_or(Theme::Phantom);
    let mode = p.mode.unwrap_or(Mode::Exp);
    let supported = match mode {
        Mode::Exp | Mode::Investment => true,
        Mode::Collectible | Mode::MonthlySquad | Mode::DeepExploration => theme != Theme::BlackFlow,
        Mode::CollapsalParadigms => theme == Theme::Sami,
        Mode::FastPass => theme == Theme::Sarkaz,
        Mode::FindPlaytime => theme == Theme::JieGarden,
        Mode::BlackFlowBabyAnimal | Mode::BlackFlowStartRun => theme == Theme::BlackFlow,
    };
    if !supported {
        return Err("Roguelike `mode` is not supported by the selected `theme`");
    }
    if mode == Mode::FindPlaytime && p.find_play_time_target.is_none() {
        return Err("Roguelike mode 20001 requires `find_playTime_target`");
    }
    if p.only_start_with_elite_two == Some(true) && p.start_with_elite_two != Some(true) {
        return Err("`only_start_with_elite_two` requires `start_with_elite_two`");
    }
    if p.start_with_elite_two == Some(true) && mode != Mode::Collectible {
        return Err("`start_with_elite_two` requires Roguelike mode 4");
    }
    if theme == Theme::Sami
        && p.start_foldartal_list
            .as_ref()
            .is_some_and(|list| list.iter().all(String::is_empty))
    {
        return Err("`start_foldartal_list` requires a non-empty name");
    }
    if mode == Mode::BlackFlowStartRun {
        let animals = p
            .blackflow_start_animals
            .as_deref()
            .ok_or("Roguelike mode 30003 requires `blackflow_start_animals` (use [] for none)")?;
        if p.blackflow_start_rewards.is_none() {
            return Err("Roguelike mode 30003 requires `blackflow_start_rewards` (use 0 for none)");
        }
        if animals.len() > 2 || animals == [BlackFlowAnimal::FeatheredSerpent; 2] {
            return Err(
                "`blackflow_start_animals` allows at most two animals and one feathered serpent",
            );
        }
        if p.blackflow_start_utopia == Some(true) {
            let priority = p
                .blackflow_start_reward_priority
                .as_deref()
                .unwrap_or_default();
            if priority.is_empty()
                || priority
                    .iter()
                    .enumerate()
                    .any(|(i, r)| priority[..i].contains(r))
            {
                return Err(
                    "`blackflow_start_utopia` requires a non-empty `blackflow_start_reward_priority` without duplicates",
                );
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use serde_json::{Value, json};

    use crate::{Roguelike, TaskParams};

    #[test]
    fn construct_from_wire() {
        for (kind, params, valid) in [
            ("Copilot", json!({}), false),
            (
                "Copilot",
                json!({"filename": "a", "copilot_list": [], "future": null}),
                true,
            ),
            ("Copilot", json!({"copilot_list": [{"filename":"a"}]}), true),
            ("ParadoxCopilot", json!({"filename":"a"}), true),
            (
                "ParadoxCopilot",
                json!({"filename":"a", "list":["b"]}),
                true,
            ),
            ("ParadoxCopilot", json!({}), false),
            ("Infrast", json!({"mode":10000}), false),
            ("Infrast", json!({"mode":10000, "filename":"a"}), true),
            (
                "Reclamation",
                json!({"mode":1, "tools_to_craft":["A"]}),
                true,
            ),
            ("Reclamation", json!({"theme":"Tales", "mode":16}), false),
            (
                "Reclamation",
                json!({"theme":"RelaunchAnchor", "mode":48}),
                true,
            ),
            (
                "Roguelike",
                json!({"theme":"JieGarden", "mode":20001}),
                false,
            ),
            (
                "Roguelike",
                json!({"theme":"JieGarden", "mode":20001, "find_playTime_target":2}),
                true,
            ),
            (
                "Roguelike",
                json!({"theme":"Sami", "start_foldartal_list":[]}),
                false,
            ),
            ("Roguelike", json!({"theme":"BlackFlow", "mode":6}), false),
            (
                "Roguelike",
                json!({"mode":4, "start_with_elite_two":true, "only_start_with_elite_two":false, "starts_count":2}),
                true,
            ),
            ("SingleStep", json!({"subtype":"start"}), false),
            (
                "SingleStep",
                json!({"type":"copilot","subtype":"start"}),
                true,
            ),
            (
                "Roguelike",
                json!({"mode":4, "only_start_with_elite_two":true}),
                false,
            ),
            (
                "SingleStep",
                json!({"type":"copilot","subtype":"stage","details":{"stage_name":"1-7"}}),
                true,
            ),
            (
                "SingleStep",
                json!({"type":"copilot","subtype":"action"}),
                false,
            ),
        ] {
            let task = serde_json::from_value::<TaskParams>(json!({"type":kind,"params":params}));
            assert_eq!(task.is_ok(), valid, "{kind}: {params}");
            if let Ok(task) = task {
                assert_eq!(json!(task.as_params()), params);
            }
        }
    }

    #[test]
    fn blackflow_start_run() {
        let mut params = json!({"theme":"BlackFlow","mode":30003});
        let valid = |params: &Value| serde_json::from_value::<Roguelike>(params.clone()).is_ok();
        assert!(!valid(&params));
        params["blackflow_start_animals"] = json!([]);
        assert!(!valid(&params));
        params["blackflow_start_rewards"] = json!(0);
        assert!(valid(&params));
        params["blackflow_start_animals"] =
            json!(["swaddled_feathered_serpent", "swaddled_feathered_serpent"]);
        assert!(!valid(&params));
        params["blackflow_start_animals"] = json!(["swaddled_cat", "swaddled_cat"]);
        assert!(valid(&params));
        params["blackflow_start_utopia"] = json!(true);
        assert!(!valid(&params));
        params["blackflow_start_reward_priority"] = json!(["dragon", "hydra", "dragon"]);
        assert!(!valid(&params));
        params["blackflow_start_reward_priority"] = json!(["dragon", "hydra"]);
        assert!(valid(&params));
    }
}
