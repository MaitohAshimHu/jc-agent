use anyhow::Result;
use inquire::{Confirm, Select, Text};
use uuid::Uuid;

use super::{required_text, SkillAction};
use crate::storage::db::{Database, Skill};

const PRESETS: [(&str, &str); 4] = [
    ("Custom", ""),
    ("General Coding", "Help maintain and debug code. Explain changes and suggest focused verification."),
    ("Defensive Binary Analysis", "Explain program behavior and document defensive findings and mitigations."),
    ("Web and Mobile Security Review", "Review application code and configuration. Prioritize defensive mitigations and secure defaults."),
];

pub(crate) fn run(db: &Database, action: SkillAction) -> Result<()> {
    if matches!(action, SkillAction::Add) {
        let names = PRESETS.iter().map(|(name, _)| *name).collect();
        let selection = Select::new("Skill template", names).raw_prompt()?;
        let (name, prompt) = PRESETS[selection.index];
        let mut skill = Skill {
            id: Uuid::new_v4().to_string(),
            name: if prompt.is_empty() {
                String::new()
            } else {
                name.into()
            },
            description: String::new(),
            system_prompt: prompt.into(),
            is_active: false,
        };
        edit(db, &mut skill)?;
        return Ok(());
    }

    let mut skills = db.list_skills()?;
    if matches!(action, SkillAction::List) {
        if skills.is_empty() {
            println!("No saved skills.");
        }
        for skill in skills {
            let status = if skill.is_active { " (active)" } else { "" };
            println!("{}{status}\t{}", skill.name, skill.description);
        }
        return Ok(());
    }

    let mut names: Vec<_> = skills.iter().map(|skill| skill.name.as_str()).collect();
    if matches!(action, SkillAction::Activate) {
        names.push("Disable active skill");
    }
    if names.is_empty() {
        println!("No saved skills.");
        return Ok(());
    }
    let index = Select::new("Skill", names).raw_prompt()?.index;
    match action {
        SkillAction::Activate => {
            db.activate_skill(skills.get(index).map(|skill| skill.id.as_str()))
        }
        SkillAction::Edit => edit(db, &mut skills[index]),
        SkillAction::Delete => {
            let skill = &skills[index];
            if Confirm::new(&format!("Delete {}?", skill.name))
                .with_default(false)
                .prompt()?
            {
                db.delete_skill(&skill.id)?;
            }
            Ok(())
        }
        SkillAction::Add | SkillAction::List => unreachable!(),
    }
}

fn edit(db: &Database, skill: &mut Skill) -> Result<()> {
    skill.name = required_text("Name", Some(&skill.name))?;
    skill.description = Text::new("Description")
        .with_initial_value(&skill.description)
        .prompt()?;
    skill.system_prompt = required_text("System prompt", Some(&skill.system_prompt))?;
    db.save_skill(skill)?;
    println!("Saved {}.", skill.name);
    Ok(())
}
