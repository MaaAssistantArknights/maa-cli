//! Constraints on the final combination of parameters, after overrides and answers.

use crate::{
    BlackFlowAnimal, InfrastMode, ReclamationMode, ReclamationTheme, Roguelike, RoguelikeMode,
    RoguelikeTheme, StepSubtype, TaskParams,
};

impl TaskParams {
    /// Checks parameter combinations that can be decided without loading game resources.
    ///
    /// # Errors
    ///
    /// Returns the violated constraint for a task that cannot run as configured.
    pub fn validate(&self) -> Result<(), &'static str> {
        match self {
            Self::Infrast(p) if p.mode == Some(InfrastMode::Custom) && p.filename.is_none() => {
                Err("custom Infrast mode requires `filename`")
            }
            Self::Copilot(p) if p.filename.is_none() && p.copilot_list.is_none() => {
                Err("Copilot requires `filename` or `copilot_list`")
            }
            Self::ParadoxCopilot(p) if p.filename.is_none() && p.list.is_none() => {
                Err("ParadoxCopilot requires `filename` or `list`")
            }
            Self::Reclamation(p) => {
                let tales = p.theme.unwrap_or(ReclamationTheme::Tales) == ReclamationTheme::Tales;
                let mode = p.mode.unwrap_or(ReclamationMode::NoSave);
                if tales != matches!(mode, ReclamationMode::NoSave | ReclamationMode::InSave) {
                    return Err(
                        "Reclamation modes 0 and 1 require Tales, 16, 32 and 48 require RelaunchAnchor",
                    );
                }
                Ok(())
            }
            Self::Roguelike(p) => p.validate(),
            Self::SingleStep(p) => {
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
            _ => Ok(()),
        }
    }
}

impl Roguelike {
    fn validate(&self) -> Result<(), &'static str> {
        use RoguelikeMode as Mode;
        use RoguelikeTheme as Theme;

        let theme = self.theme.unwrap_or(Theme::Phantom);
        let mode = self.mode.unwrap_or(Mode::Exp);
        let supported = match mode {
            Mode::Exp | Mode::Investment => true,
            Mode::Collectible | Mode::MonthlySquad | Mode::DeepExploration => {
                theme != Theme::BlackFlow
            }
            Mode::CollapsalParadigms => theme == Theme::Sami,
            Mode::FastPass => theme == Theme::Sarkaz,
            Mode::FindPlaytime => theme == Theme::JieGarden,
            Mode::BlackFlowBabyAnimal | Mode::BlackFlowStartRun => theme == Theme::BlackFlow,
        };
        if !supported {
            return Err("Roguelike `mode` is not supported by the selected `theme`");
        }
        if mode == Mode::FindPlaytime && self.find_play_time_target.is_none() {
            return Err("Roguelike mode 20001 requires `find_playTime_target`");
        }
        if self.only_start_with_elite_two == Some(true) && self.start_with_elite_two != Some(true) {
            return Err("`only_start_with_elite_two` requires `start_with_elite_two`");
        }
        if self.start_with_elite_two == Some(true) && mode != Mode::Collectible {
            return Err("`start_with_elite_two` requires Roguelike mode 4");
        }
        if theme == Theme::Sami
            && self
                .start_foldartal_list
                .as_ref()
                .is_some_and(|list| list.iter().all(String::is_empty))
        {
            return Err("`start_foldartal_list` requires a non-empty name");
        }
        if mode == Mode::BlackFlowStartRun {
            let animals = self.blackflow_start_animals.as_deref().ok_or(
                "Roguelike mode 30003 requires `blackflow_start_animals` (use [] for none)",
            )?;
            if self.blackflow_start_rewards.is_none() {
                return Err(
                    "Roguelike mode 30003 requires `blackflow_start_rewards` (use 0 for none)",
                );
            }
            if animals.len() > 2 || animals == [BlackFlowAnimal::FeatheredSerpent; 2] {
                return Err(
                    "`blackflow_start_animals` allows at most two animals and one feathered serpent",
                );
            }
            if self.blackflow_start_utopia == Some(true) {
                let priority = self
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
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    #[test]
    fn validate_combinations() {
        for (kind, params, valid) in [
            ("Copilot", json!({}), false),
            ("Copilot", json!({"copilot_list": [{"filename":"a"}]}), true),
            ("ParadoxCopilot", json!({"filename":"a"}), true),
            ("ParadoxCopilot", json!({}), false),
            ("Infrast", json!({"mode":10000}), false),
            ("Infrast", json!({"mode":10000, "filename":"a"}), true),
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
            let task: TaskParams =
                serde_json::from_value(json!({"type":kind,"params":params})).unwrap();
            assert_eq!(task.validate().is_ok(), valid, "{kind}: {params}");
        }
    }

    #[test]
    fn blackflow_start_run() {
        let mut params = json!({"theme":"BlackFlow","mode":30003});
        let valid = |params: &Value| {
            serde_json::from_value::<Roguelike>(params.clone())
                .unwrap()
                .validate()
                .is_ok()
        };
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
