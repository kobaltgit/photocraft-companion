pub mod action;
pub mod context;
pub mod manifest;
pub mod pipeline;
pub mod widget;

#[cfg(test)]
mod tests;

pub use action::{ActionRequest, AlgorithmConfig, PluginCommandStep, PluginIpcAction, SubAction};
pub use context::{
    BridgeOperations, ExecutionState, Plugin, PluginContext, PluginResult, SharedExecutionStatus,
};
pub use manifest::{
    is_safe_model_filename, ModelAuxFile, ModelRequirement, PluginInputSource, PluginLocaleInfo,
    PluginManifest, PluginOutputMode, PluginType, RuntimeToolRequirement,
};
pub use pipeline::{
    AiOutputType, AiPipelineConfig, AiTask, ExecutionProviderPreference, NormalizationMode,
};
pub use widget::{
    BannerStyle, DynamicBadgeState, InteractiveUiConfig, ModifierItemConfig, TabItem, WidgetNode,
    IPC_SUB_ACTIVE_LAYER_IMAGE, IPC_SUB_DOCUMENT_REVISION, IPC_SUB_SELECTION_STATE,
    IPC_SUB_SESSION_COLORS,
};
