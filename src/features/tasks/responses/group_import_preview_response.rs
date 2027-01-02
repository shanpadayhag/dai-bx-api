use serde::Serialize;

use crate::features::tasks::entities::group_import::{PlainTask, PlainTaskReason};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlainTaskResponse {
    pub task_name: String,
    pub card_title: String,
    pub reason: &'static str,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupImportPreviewResponse {
    pub plain_tasks: Vec<PlainTaskResponse>,
}

impl From<Vec<PlainTask>> for GroupImportPreviewResponse {
    fn from(plain_tasks: Vec<PlainTask>) -> Self {
        Self {
            plain_tasks: plain_tasks
                .into_iter()
                .map(|plain_task| PlainTaskResponse {
                    task_name: plain_task.task_name,
                    card_title: plain_task.card_title,
                    reason: match plain_task.reason {
                        PlainTaskReason::CardIsTask => "task",
                        PlainTaskReason::CardIsGroup => "group",
                        PlainTaskReason::CardAlreadyTaken => "taken",
                    },
                })
                .collect(),
        }
    }
}
