<template>
  <div class="checklists-workspace">
    <div class="registry-shell">
      <CosmicTopStatus title="Checklist" />

      <section class="panel registry-main">
        <div class="screen-shell">
          <article class="stage-card checklist-workspace">
            <template v-if="!checklistDetailRecord">
              <div class="checklist-manager-controls">
                <label class="field-control full checklist-manager-search">
                  <input
                    v-model="checklistSearchQuery"
                    type="search"
                    placeholder="Search checklists and templates..."
                  />
                </label>
                <div class="checklist-manager-actions">
                  <BaseButton size="sm" icon-left="plus" @click="openChecklistCreationModal">New</BaseButton>
                  <BaseButton size="sm" variant="secondary" icon-left="filter" @click="showChecklistFilterNotice">Filter</BaseButton>
                  <BaseButton size="sm" variant="secondary" icon-left="edit" @click="openTemplateBuilderFromChecklist">
                    Template Builder
                  </BaseButton>
                </div>
              </div>

              <div class="checklist-overview-tabs">
                <button
                  type="button"
                  class="checklist-overview-tab"
                  :class="{ active: checklistWorkspaceView === 'active' }"
                  @click="setChecklistWorkspaceView('active')"
                >
                  Active Checklists ({{ checklistActiveCount }})
                </button>
                <button
                  type="button"
                  class="checklist-overview-tab"
                  :class="{ active: checklistWorkspaceView === 'templates' }"
                  @click="setChecklistWorkspaceView('templates')"
                >
                  Templates ({{ checklistTemplateCount }})
                </button>
              </div>
            </template>

            <div v-if="checklistWorkspaceView === 'active'">
              <div v-if="checklistDetailRecord" class="checklist-detail-view">
                <div class="checklist-detail-header">
                  <BaseButton variant="ghost" size="sm" icon-left="chevron-left" @click="closeChecklistDetailView">Back</BaseButton>
                  <div class="checklist-detail-title">
                    <h4>{{ checklistDetailRecord.name }}</h4>
                    <p>{{ checklistDescriptionLabel(checklistDetailRecord.description) }}</p>
                    <div class="checklist-chip-row">
                      <span class="checklist-chip" :class="modeChipClass(checklistDetailRecord.mode)">
                        {{ checklistDetailRecord.mode }}
                      </span>
                      <span class="checklist-chip" :class="syncChipClass(checklistDetailRecord.sync_state)">
                        {{ checklistDetailRecord.sync_state }}
                      </span>
                      <span class="checklist-chip" :class="statusChipClass(checklistDetailRecord.checklist_status)">
                        {{ checklistDetailRecord.checklist_status }}
                      </span>
                      <span class="checklist-chip checklist-chip-muted">
                        {{ checklistOriginLabel(checklistDetailRecord.origin_type) }}
                      </span>
                      <span class="checklist-chip checklist-chip-muted">
                        {{ checklistMissionLabel(checklistDetailRecord.mission_uid) }}
                      </span>
                    </div>
                    <div class="checklist-detail-actions">
                      <BaseButton
                        v-if="canCreateFromDetailTemplate"
                        size="sm"
                        variant="secondary"
                        icon-left="plus"
                        @click="createChecklistFromDetailTemplate"
                      >
                        Create from Template
                      </BaseButton>
                      <BaseButton
                        size="sm"
                        variant="secondary"
                        icon-left="link"
                        :disabled="checklistLinkMissionSubmitting"
                        @click="openChecklistMissionLinkModal"
                      >
                        Link Mission
                      </BaseButton>
                      <BaseButton
                        size="sm"
                        variant="danger"
                        icon-left="trash"
                        :disabled="checklistDeleteBusy"
                        @click="deleteChecklistFromDetail"
                      >
                        Delete
                      </BaseButton>
                    </div>
                  </div>
                  <div class="checklist-detail-progress">
                    <strong>{{ Math.round(checklistDetailRecord.progress) }}%</strong>
                    <span>Complete</span>
                  </div>
                </div>

                <div class="checklist-progress-track">
                  <span class="checklist-progress-value" :style="{ width: progressWidth(checklistDetailRecord.progress) }"></span>
                </div>

                <div class="checklist-detail-summary">
                  <span>{{ checklistDetailRecord.complete_count }} Complete</span>
                  <span>{{ checklistDetailRecord.pending_count }} Pending</span>
                  <span>{{ checklistDetailRecord.late_count }} Late</span>
                </div>

                <div class="checklist-task-toolbar">
                  <label class="checklist-task-input">
                    <input v-model="checklistTaskDueDraft" type="number" step="1" min="-1440" placeholder="auto" />
                    <span>Due minutes</span>
                  </label>
                  <BaseButton size="sm" icon-left="plus" @click="addChecklistTaskFromDetail">Add</BaseButton>
                </div>

                <table class="mini-table checklist-detail-table">
                  <thead>
                    <tr>
                      <th>#</th>
                      <th>Done</th>
                      <th v-for="column in checklistDetailColumns" :key="`detail-header-${column.uid}`">
                        {{ column.name }}
                      </th>
                      <th>Due Relative DTG</th>
                      <th>Status</th>
                      <th>Complete DTG</th>
                    </tr>
                  </thead>
                  <tbody>
                    <tr
                      v-for="row in checklistDetailRows"
                      :key="row.id"
                      :class="{ 'checklist-row-complete': row.done }"
                    >
                      <td>{{ row.number }}</td>
                      <td>
                        <button
                          type="button"
                          class="checklist-done-button"
                          :disabled="!row.task_uid || checklistTaskStatusBusyByTaskUid[row.task_uid]"
                          @click="toggleChecklistTaskDone(row)"
                        >
                          <span class="checklist-done-indicator" :class="{ done: row.done }">{{ row.done ? "X" : "" }}</span>
                        </button>
                      </td>
                      <td v-for="column in checklistDetailColumns" :key="`detail-cell-${row.id}-${column.uid}`">
                        {{ row.column_values[column.uid] || "-" }}
                      </td>
                      <td>{{ row.due }}</td>
                      <td>
                        <span class="checklist-chip" :class="statusChipClass(row.status)">{{ row.status }}</span>
                      </td>
                      <td>{{ row.completeDtg }}</td>
                    </tr>
                    <tr v-if="!checklistDetailRows.length">
                      <td :colspan="checklistDetailColumns.length + 5">No tasks yet.</td>
                    </tr>
                  </tbody>
                </table>
              </div>

              <div v-else class="checklist-overview-list">
                <button
                  v-for="checklist in filteredChecklistCards"
                  :key="checklist.uid"
                  class="checklist-overview-card"
                  type="button"
                  @click="openChecklistDetailView(checklist.uid)"
                >
                  <div class="checklist-overview-content">
                    <div class="checklist-overview-head">
                      <h4>{{ checklist.name }}</h4>
                      <div class="checklist-chip-row">
                        <span class="checklist-chip" :class="modeChipClass(checklist.mode)">{{ checklist.mode }}</span>
                        <span class="checklist-chip" :class="syncChipClass(checklist.sync_state)">{{ checklist.sync_state }}</span>
                        <span class="checklist-chip" :class="statusChipClass(checklist.checklist_status)">
                          {{ checklist.checklist_status }}
                        </span>
                        <span class="checklist-chip checklist-chip-muted">
                          {{ checklistOriginLabel(checklist.origin_type) }}
                        </span>
                        <span class="checklist-chip checklist-chip-muted">
                          {{ checklistMissionLabel(checklist.mission_uid) }}
                        </span>
                      </div>
                    </div>
                    <p>{{ checklistDescriptionLabel(checklist.description) }}</p>
                    <div class="checklist-overview-meta">
                      <span>{{ formatChecklistDateTime(checklist.created_at) }}</span>
                      <span>Tasks: {{ checklist.tasks.length }}</span>
                      <span>Progress: {{ Math.round(checklist.progress) }}%</span>
                    </div>
                  </div>
                  <div class="checklist-overview-stats">
                    <div class="checklist-overview-counts">
                      <span>{{ checklist.complete_count }} Complete</span>
                      <span>{{ checklist.pending_count }} Pending</span>
                      <span>{{ checklist.late_count }} Late</span>
                    </div>
                    <div class="checklist-progress-track compact">
                      <span class="checklist-progress-value" :style="{ width: progressWidth(checklist.progress) }"></span>
                    </div>
                    <span class="checklist-overview-arrow" aria-hidden="true">></span>
                  </div>
                </button>
                <p v-if="!filteredChecklistCards.length" class="template-modal-empty">
                  No active checklist instances match your search.
                </p>
              </div>
            </div>

            <div v-else class="checklist-template-list">
              <div v-if="showChecklistImportCsv" class="screen-grid two-col">
                <article class="stage-card">
                  <h4>CSV Upload</h4>
                  <div class="field-grid single-col">
                  <div class="field-control full">
                    <span>Select CSV File</span>
                    <input id="checklist-csv-upload-input" class="csv-upload-native" type="file" accept=".csv,.cvf,text/csv,text/cvf" @click="prepareCsvUploadPicker" @change="handleCsvUpload" />
                    <div class="csv-upload-picker">
                      <label for="checklist-csv-upload-input" class="csv-upload-trigger cui-btn inline-flex items-center justify-center gap-2 font-semibold tracking-[0.02em] cui-btn--secondary cui-btn--sm cui-tone-primary cui-btn--action">Choose File</label>
                      <span class="csv-upload-filename">{{ csvImportFilename || "No file chosen" }}</span>
                    </div>
                  </div>
                  </div>
                  <ul class="stack-list csv-meta">
                    <li><strong>Selected File</strong><span>{{ csvImportFilename || "No file selected" }}</span></li>
                    <li><strong>Header Columns</strong><span>{{ csvImportHeaders.length }}</span></li>
                    <li><strong>Task Rows</strong><span>{{ csvImportRows.length }}</span></li>
                    <li><strong>Template Type</strong><span>CSV Import</span></li>
                  </ul>
                  <div class="template-modal-actions" style="margin-top: 12px;">
                    <BaseButton variant="ghost" size="sm" icon-left="chevron-left" @click="closeChecklistImportView">Back</BaseButton>
                    <BaseButton size="sm" variant="secondary" icon-left="eye" @click="previewCsvAction" :disabled="!csvImportHeaders.length">Preview</BaseButton>
                    <BaseButton size="sm" icon-left="upload" @click="importChecklistFromCsvAction" :disabled="!csvImportHeaders.length || !csvImportRows.length || checklistCsvImportLoading">Import</BaseButton>
                  </div>
                </article>

                <article class="stage-card">
                  <h4>CSV Preview</h4>
                  <div v-if="csvImportHeaders.length && csvImportRows.length" class="csv-preview">
                    <table class="mini-table">
                      <thead>
                        <tr><th>#</th><th v-for="(header, headerIndex) in csvImportHeaders" :key="`csv-header-${headerIndex}`">{{ header }}</th></tr>
                      </thead>
                      <tbody>
                        <tr v-for="(row, rowIndex) in csvImportPreviewRows" :key="`csv-row-${rowIndex}`">
                          <td>{{ rowIndex + 1 }}</td>
                          <td v-for="(header, columnIndex) in csvImportHeaders" :key="`csv-cell-${rowIndex}-${columnIndex}`">{{ row[columnIndex] || "-" }}</td>
                        </tr>
                      </tbody>
                    </table>
                    <p v-if="csvImportRows.length > csvImportPreviewRows.length" class="csv-preview-note">Showing first {{ csvImportPreviewRows.length }} of {{ csvImportRows.length }} rows.</p>
                  </div>
                  <div v-else class="builder-preview">
                    <p>Upload a CSV file to preview its columns.</p>
                    <p>The first row becomes the column headers for your template.</p>
                  </div>
                </article>
              </div>

              <div v-else class="checklist-template-workspace">
                <article class="checklist-template-library-pane">
                  <div class="checklist-template-library-head">
                    <h4>Template Library</h4>
                    <p>Select a template or CSV import entry to edit.</p>
                  </div>
                  <div class="checklist-template-library-list">
                    <button
                      v-for="template in filteredChecklistTemplates"
                      :key="`checklist-template-${template.uid}`"
                      type="button"
                      class="checklist-template-library-item"
                      :class="{
                        active:
                          checklistTemplateEditorSelectionUid === template.uid &&
                          checklistTemplateEditorSelectionSourceType === template.source_type
                      }"
                      @click="selectChecklistTemplateForEditor(template.uid, template.source_type)"
                    >
                      <div class="checklist-template-head">
                        <h4>{{ template.name }}</h4>
                        <div class="checklist-chip-row">
                          <span class="checklist-chip checklist-chip-info">{{ template.columns }} Columns</span>
                          <span v-if="template.source_type === 'csv_import'" class="checklist-chip checklist-chip-muted">
                            CSV Import
                          </span>
                        </div>
                      </div>
                      <p>{{ template.description || "Template catalog entry for checklist creation." }}</p>
                      <div class="checklist-template-meta">
                        <span v-if="template.created_at">Created: {{ formatChecklistDateTime(template.created_at) }}</span>
                        <span v-if="template.owner">By: {{ template.owner }}</span>
                        <span v-if="template.task_rows > 0">Tasks: {{ template.task_rows }}</span>
                      </div>
                    </button>
                    <p v-if="!filteredChecklistTemplates.length" class="template-modal-empty">
                      No templates match your search.
                    </p>
                  </div>
                  <BaseButton
                    size="sm"
                    variant="secondary"
                    icon-left="upload"
                    @click="openChecklistImportFromChecklist"
                    style="margin-top: 12px; width: 100%; flex-shrink: 0;"
                  >
                    Import from CSV
                  </BaseButton>
                </article>

                <article class="checklist-template-editor-pane">
                  <div class="checklist-template-editor-header">
                    <div>
                      <h4>{{ checklistTemplateEditorTitle }}</h4>
                      <p>{{ checklistTemplateEditorSubtitle }}</p>
                    </div>
                    <div class="checklist-template-editor-actions">
                      <BaseButton size="sm" icon-left="plus" @click="startNewChecklistTemplateDraft">New</BaseButton>
                      <BaseButton
                        size="sm"
                        variant="secondary"
                        icon-left="plus"
                        :disabled="!canAddChecklistTemplateColumn"
                        @click="addChecklistTemplateColumn"
                      >
                        Add Column
                      </BaseButton>
                      <BaseButton
                        size="sm"
                        variant="secondary"
                        icon-left="save"
                        :disabled="!canSaveChecklistTemplateDraft"
                        @click="saveChecklistTemplateDraft"
                      >
                        Save
                      </BaseButton>
                      <BaseButton
                        size="sm"
                        variant="secondary"
                        icon-left="save"
                        :disabled="!canSaveChecklistTemplateDraftAsNew"
                        @click="saveChecklistTemplateDraftAsNew"
                      >
                        Save As New
                      </BaseButton>
                      <BaseButton
                        size="sm"
                        variant="secondary"
                        icon-left="layers"
                        :disabled="!canCloneChecklistTemplateDraft"
                        @click="cloneChecklistTemplateDraft"
                      >
                        Clone
                      </BaseButton>
                      <BaseButton
                        size="sm"
                        variant="secondary"
                        icon-left="file"
                        :disabled="!canArchiveChecklistTemplateDraft"
                        @click="archiveChecklistTemplateDraft"
                      >
                        Archive
                      </BaseButton>
                      <BaseButton
                        size="sm"
                        variant="secondary"
                        icon-left="upload"
                        :disabled="!canConvertChecklistTemplateDraft"
                        @click="convertChecklistTemplateDraftToServerTemplate"
                      >
                        Convert to Template
                      </BaseButton>
                      <BaseButton
                        size="sm"
                        variant="danger"
                        icon-left="trash"
                        :disabled="!canDeleteChecklistTemplateDraft"
                        @click="deleteChecklistTemplateDraft"
                      >
                        Delete
                      </BaseButton>
                    </div>
                  </div>

                  <div class="checklist-template-editor-form">
                    <div class="field-grid">
                      <label class="field-control">
                        <span>Template Name</span>
                        <input
                          v-model="checklistTemplateDraftName"
                          type="text"
                          :disabled="isChecklistTemplateDraftReadonly"
                        />
                      </label>
                      <label class="field-control full">
                        <span>Description</span>
                        <textarea
                          v-model="checklistTemplateDraftDescription"
                          rows="3"
                          :disabled="isChecklistTemplateDraftReadonly"
                        ></textarea>
                      </label>
                    </div>

                    <p class="checklist-template-editor-note">
                      System column <strong>DUE_RELATIVE_DTG</strong> is pinned first and enforced as
                      <strong>RELATIVE_TIME</strong>.
                    </p>

                    <div class="checklist-template-column-scroll">
                      <table class="mini-table checklist-template-column-table">
                        <thead>
                          <tr>
                            <th>#</th>
                            <th>Name</th>
                            <th>Type</th>
                            <th>Editable</th>
                            <th>BG</th>
                            <th>Text</th>
                            <th>Actions</th>
                          </tr>
                        </thead>
                        <tbody>
                          <tr
                            v-for="(column, columnIndex) in checklistTemplateDraftColumns"
                            :key="`checklist-template-column-${column.column_uid || columnIndex}`"
                          >
                            <td>{{ columnIndex + 1 }}</td>
                            <td>
                              <input
                                class="checklist-template-column-input"
                                :value="column.column_name"
                                type="text"
                                :disabled="isChecklistTemplateDraftReadonly || isChecklistTemplateDueColumn(column)"
                                @input="setChecklistTemplateColumnName(columnIndex, $event)"
                              />
                            </td>
                            <td>
                              <select
                                class="checklist-template-column-input"
                                :value="column.column_type"
                                :disabled="isChecklistTemplateDraftReadonly || isChecklistTemplateDueColumn(column)"
                                @change="setChecklistTemplateColumnType(columnIndex, $event)"
                              >
                                <option v-for="columnType in checklistTemplateColumnTypeOptions" :key="columnType" :value="columnType">
                                  {{ columnType }}
                                </option>
                              </select>
                            </td>
                            <td class="checklist-template-column-checkbox">
                              <input
                                type="checkbox"
                                :checked="Boolean(column.column_editable)"
                                :disabled="isChecklistTemplateDraftReadonly || isChecklistTemplateDueColumn(column)"
                                @change="setChecklistTemplateColumnEditable(columnIndex, $event)"
                              />
                            </td>
                            <td>
                              <input
                                class="checklist-template-color-input"
                                type="color"
                                :value="checklistTemplateColumnColorValue(column.background_color)"
                                :disabled="isChecklistTemplateDraftReadonly"
                                @input="setChecklistTemplateColumnBackgroundColor(columnIndex, $event)"
                              />
                            </td>
                            <td>
                              <input
                                class="checklist-template-color-input"
                                type="color"
                                :value="checklistTemplateColumnColorValue(column.text_color)"
                                :disabled="isChecklistTemplateDraftReadonly"
                                @input="setChecklistTemplateColumnTextColor(columnIndex, $event)"
                              />
                            </td>
                            <td>
                              <div class="checklist-template-column-actions">
                                <BaseButton
                                  size="sm"
                                  variant="secondary"
                                  icon-left="chevron-left"
                                  :disabled="!canMoveChecklistTemplateColumnUp(columnIndex)"
                                  @click="moveChecklistTemplateColumnUp(columnIndex)"
                                >
                                  Up
                                </BaseButton>
                                <BaseButton
                                  size="sm"
                                  variant="secondary"
                                  icon-left="chevron-right"
                                  :disabled="!canMoveChecklistTemplateColumnDown(columnIndex)"
                                  @click="moveChecklistTemplateColumnDown(columnIndex)"
                                >
                                  Down
                                </BaseButton>
                                <BaseButton
                                  size="sm"
                                  variant="danger"
                                  icon-left="trash"
                                  :disabled="!canDeleteChecklistTemplateColumn(columnIndex)"
                                  @click="deleteChecklistTemplateColumn(columnIndex)"
                                >
                                  Delete
                                </BaseButton>
                              </div>
                            </td>
                          </tr>
                          <tr v-if="!checklistTemplateDraftColumns.length">
                            <td colspan="7">No columns configured.</td>
                          </tr>
                        </tbody>
                      </table>
                    </div>

                    <p class="template-modal-hint">{{ checklistTemplateEditorStatusLabel }}</p>
                  </div>
                </article>
              </div>
            </div>
          </article>
        </div>
      </section>
    </div>

    <BaseModal
      :open="checklistTemplateModalOpen"
      title="Create Checklist from Template"
      @close="closeChecklistTemplateModal"
    >
      <div class="template-modal">
        <label class="field-control full">
          <span>Checklist Name</span>
          <input v-model="checklistTemplateNameDraft" type="text" placeholder="Mission Checklist" />
        </label>

        <div v-if="checklistTemplateOptions.length" class="template-modal-list">
          <BaseSelect
            v-model="checklistTemplateSelectionKey"
            label="Template"
            :options="checklistTemplateSelectOptions"
          />
          <p v-if="selectedChecklistTemplateOption" class="template-modal-hint">
            {{ selectedChecklistTemplateOption.columns }} columns
            <span v-if="selectedChecklistTemplateOption.task_rows > 0">
              | {{ selectedChecklistTemplateOption.task_rows }} tasks
            </span>
            <span v-if="selectedChecklistTemplateOption.source_type === 'csv_import'"> | sourced from CSV import</span>
          </p>
        </div>
        <p v-else class="template-modal-empty">No checklist templates available.</p>

        <div class="template-modal-actions">
          <BaseButton variant="ghost" icon-left="undo" @click="closeChecklistTemplateModal">Cancel</BaseButton>
          <BaseButton
            icon-left="plus"
            :disabled="checklistTemplateSubmitting || !checklistTemplateSelectionKey"
            @click="submitChecklistTemplateSelection"
          >
            {{ checklistTemplateSubmitting ? "Creating..." : "Create" }}
          </BaseButton>
        </div>
      </div>
    </BaseModal>

    <BaseModal
      :open="checklistLinkMissionModalOpen"
      title="Link Checklist to Mission"
      @close="closeChecklistMissionLinkModal"
    >
      <div class="template-modal">
        <p class="template-modal-hint">Associate this checklist with a mission or leave it unscoped.</p>
        <BaseSelect v-model="checklistLinkMissionSelectionUid" label="Mission" :options="checklistMissionLinkSelectOptions" />
        <div class="template-modal-actions">
          <BaseButton
            variant="ghost"
            icon-left="undo"
            :disabled="checklistLinkMissionSubmitting"
            @click="closeChecklistMissionLinkModal"
          >
            Cancel
          </BaseButton>
          <BaseButton
            icon-left="link"
            :disabled="checklistLinkMissionSubmitting || !canSubmitChecklistMissionLink"
            @click="submitChecklistMissionLink"
          >
            {{ checklistLinkMissionSubmitting ? "Saving..." : checklistLinkMissionActionLabel }}
          </BaseButton>
        </div>
      </div>
    </BaseModal>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { useRoute } from "vue-router";
import { get } from "../api/client";
import { endpoints } from "../api/endpoints";
import {
  addChecklistTask,
  createChecklistFromTemplate,
  createChecklistRunFromCsvImport,
  deleteChecklistByUid,
  fetchChecklistByUid,
  importChecklistCsv,
  linkChecklistToMission,
  updateChecklistTaskStatus
} from "../api/checklists";
import { useApiErrorToast } from "../composables/useApiErrorToast";
import { useChecklistCsvUpload } from "../composables/useChecklistCsvUpload";
import { useChecklistTemplateCrud } from "../composables/useChecklistTemplateCrud";
import { useChecklistTemplateDraft } from "../composables/useChecklistTemplateDraft";
import BaseButton from "../components/BaseButton.vue";
import CosmicTopStatus from "../components/cosmic/CosmicTopStatus.vue";
import BaseModal from "../components/BaseModal.vue";
import BaseSelect from "../components/BaseSelect.vue";
import { useToastStore } from "../stores/toasts";
import { queryText } from "../utils/route-query";
import {
  buildChecklistDetailColumns,
  buildChecklistDetailRows,
  buildChecklistDraftName,
  buildChecklistTemplateSelectionKey,
  checklistDescriptionLabel,
  checklistOriginLabel,
  collectChecklistTemplateOptions,
  formatChecklistDateTime,
  mapChecklistRawToView,
  modeChipClass,
  parseChecklistTemplateSelectionKey,
  progressWidth,
  statusChipClass,
  syncChipClass,
  toEpoch,
  type ChecklistView
} from "../utils/checklist-presentation";
import type {
  ChecklistRaw,
  ChecklistTemplateDraftColumn,
  ChecklistTemplateEditorMode,
  ChecklistTemplateOption,
  ChecklistTemplateSourceType,
  MissionRaw,
  TemplateRaw
} from "../types/missions/raw";

interface Mission {
  uid: string;
  mission_name: string;
}

const DEFAULT_SOURCE_IDENTITY = "ui.operator";
const toArray = <T>(value: unknown): T[] => (Array.isArray(value) ? (value as T[]) : []);
const buildTimestampTag = (): string => new Date().toISOString().replace(/[^0-9]/g, "").slice(0, 14);

const toastStore = useToastStore();
const route = useRoute();
const { handleApiError } = useApiErrorToast({ includeDetail: true });
const {
  csvImportFilename,
  csvImportBase64,
  csvImportHeaders,
  csvImportRows,
  csvImportPreviewRows,
  clearCsvUpload,
  prepareCsvUploadPicker,
  handleCsvUpload,
  downloadCsvPreview: previewCsvAction
} = useChecklistCsvUpload();

const missions = ref<Mission[]>([]);
const checklistRecords = ref<ChecklistRaw[]>([]);
const templateRecords = ref<TemplateRaw[]>([]);
const checklistSearchQuery = ref("");
const checklistWorkspaceView = ref<"active" | "templates">("active");
const checklistCsvImportView = ref(false);
const checklistDetailUid = ref("");
const selectedChecklistUid = ref("");
const checklistTaskDueDraft = ref("");
const checklistTaskStatusBusyByTaskUid = ref<Record<string, boolean>>({});
const checklistDeleteBusy = ref(false);
const checklistLinkMissionModalOpen = ref(false);
const checklistLinkMissionSelectionUid = ref("");
const checklistLinkMissionSubmitting = ref(false);
const checklistTemplateDeleteBusyByUid = ref<Record<string, boolean>>({});
const checklistTemplateModalOpen = ref(false);
const checklistTemplateSelectionKey = ref("");
const checklistTemplateSelectionUid = ref("");
const checklistTemplateNameDraft = ref("");
const checklistTemplateSubmitting = ref(false);
const checklistTemplateEditorSelectionUid = ref("");
const checklistTemplateEditorSelectionSourceType = ref<ChecklistTemplateSourceType | "">("");
const checklistTemplateEditorMode = ref<ChecklistTemplateEditorMode>("create");
const checklistTemplateEditorDirty = ref(false);
const checklistTemplateEditorSaving = ref(false);
const checklistTemplateEditorHydrating = ref(false);
const checklistCsvImportLoading = ref(false);
const checklistTemplateDraftTemplateUid = ref("");
const checklistTemplateDraftName = ref("");
const checklistTemplateDraftDescription = ref("");
const checklistTemplateDraftColumns = ref<ChecklistTemplateDraftColumn[]>([]);

const showChecklistImportCsv = computed(() => checklistCsvImportView.value);
const isChecklistTemplateDraftReadonly = computed(() => checklistTemplateEditorMode.value === "csv_readonly");

const {
  checklistTemplateColumnTypeOptions,
  checklistTemplateColumnColorValue,
  isChecklistTemplateDueColumn,
  normalizeChecklistTemplateDraftColumns,
  toChecklistTemplateColumnPayload,
  validateChecklistTemplateDraftPayload,
  createBlankChecklistTemplateDraftColumns,
  setChecklistTemplateColumnName,
  setChecklistTemplateColumnType,
  setChecklistTemplateColumnEditable,
  setChecklistTemplateColumnBackgroundColor,
  setChecklistTemplateColumnTextColor,
  addChecklistTemplateColumn,
  canMoveChecklistTemplateColumnUp,
  canMoveChecklistTemplateColumnDown,
  moveChecklistTemplateColumnUp,
  moveChecklistTemplateColumnDown,
  canDeleteChecklistTemplateColumn,
  deleteChecklistTemplateColumn
} = useChecklistTemplateDraft({
  buildTimestampTag,
  getDraftColumns: () => checklistTemplateDraftColumns.value,
  setDraftColumns: (columns) => {
    checklistTemplateDraftColumns.value = columns as ChecklistTemplateDraftColumn[];
  },
  isReadonly: () => isChecklistTemplateDraftReadonly.value,
  isSaving: () => checklistTemplateEditorSaving.value
});

if (!checklistTemplateDraftColumns.value.length) {
  checklistTemplateDraftColumns.value = createBlankChecklistTemplateDraftColumns() as ChecklistTemplateDraftColumn[];
}

const upsertChecklistRecord = (record: ChecklistRaw) => {
  const uid = String(record.uid ?? "").trim();
  if (!uid) return;
  const next = [...checklistRecords.value];
  const index = next.findIndex((entry) => String(entry.uid ?? "").trim() === uid);
  if (index >= 0) next[index] = record;
  else next.push(record);
  checklistRecords.value = next;
};

const removeChecklistRecord = (checklistUid: string) => {
  const uid = String(checklistUid ?? "").trim();
  if (!uid) return;
  checklistRecords.value = checklistRecords.value.filter((entry) => String(entry.uid ?? "").trim() !== uid);
};

const hydrateChecklistRecord = async (checklistUid: string): Promise<ChecklistRaw | null> => {
  const uid = String(checklistUid ?? "").trim();
  if (!uid) return null;
  const detail = await fetchChecklistByUid(uid);
  upsertChecklistRecord(detail);
  return detail;
};

const checklists = computed<ChecklistView[]>(() =>
  checklistRecords.value.map(mapChecklistRawToView).filter((entry): entry is ChecklistView => entry !== null)
);

const scopedChecklistMissionUid = computed(() => queryText(route.query.mission_uid));

const missionScopedChecklists = computed(() => {
  const missionUid = scopedChecklistMissionUid.value;
  if (!missionUid) return checklists.value;
  return checklists.value.filter((entry) => String(entry.mission_uid ?? "").trim() === missionUid);
});

const allChecklistsSorted = computed(() =>
  [...missionScopedChecklists.value].sort((left, right) => {
    const diff = toEpoch(right.created_at) - toEpoch(left.created_at);
    return diff !== 0 ? diff : left.name.localeCompare(right.name);
  })
);

const checklistActiveCount = computed(() => allChecklistsSorted.value.length);
const checklistSearchNeedle = computed(() => checklistSearchQuery.value.trim().toUpperCase());

const missionNameByUid = computed(() => {
  const map = new Map<string, string>();
  missions.value.forEach((mission) => map.set(mission.uid, mission.mission_name));
  return map;
});

const checklistMissionLabel = (missionUid: string): string => {
  const uid = String(missionUid ?? "").trim();
  if (!uid) return "Unscoped";
  return missionNameByUid.value.get(uid) ?? uid;
};

const filteredChecklistCards = computed(() => {
  const needle = checklistSearchNeedle.value;
  if (!needle) return allChecklistsSorted.value;
  return allChecklistsSorted.value.filter((checklist) => {
    const haystack = [
      checklist.name,
      checklist.description,
      checklist.checklist_status,
      checklist.mode,
      checklist.sync_state,
      checklistMissionLabel(checklist.mission_uid)
    ]
      .join(" ")
      .toUpperCase();
    return haystack.includes(needle);
  });
});

const checklistDetailRecord = computed(() => {
  const detailUid = checklistDetailUid.value;
  if (!detailUid) return null;
  return missionScopedChecklists.value.find((entry) => entry.uid === detailUid) ?? null;
});

const checklistDetailRaw = computed(() => {
  const detailUid = checklistDetailUid.value;
  if (!detailUid) return null;
  return checklistRecords.value.find((entry) => String(entry.uid ?? "").trim() === detailUid) ?? null;
});

const checklistTemplateOptions = computed<ChecklistTemplateOption[]>(() =>
  collectChecklistTemplateOptions(templateRecords.value, checklistRecords.value).sort((left, right) =>
    left.name.localeCompare(right.name)
  )
);
const checklistTemplateCount = computed(() => checklistTemplateOptions.value.length);

const canCreateFromDetailTemplate = computed(() => {
  const detailUid = checklistDetailRecord.value?.uid ?? "";
  if (!detailUid) return false;
  return checklistTemplateOptions.value.some((entry) => entry.uid === detailUid);
});

const checklistDetailColumns = computed(() => buildChecklistDetailColumns(checklistDetailRaw.value));
const checklistDetailRows = computed(() => buildChecklistDetailRows(checklistDetailRaw.value));
const checklistDetailMissionUid = computed(() => String(checklistDetailRecord.value?.mission_uid ?? "").trim());

const checklistMissionLinkSelectOptions = computed(() => {
  const options: Array<{ label: string; value: string }> = [{ label: "Unscoped", value: "" }];
  const seen = new Set<string>([""]);
  [...missions.value]
    .sort((left, right) => left.mission_name.localeCompare(right.mission_name))
    .forEach((mission) => {
      const uid = String(mission.uid ?? "").trim();
      if (!uid || seen.has(uid)) return;
      seen.add(uid);
      options.push({ value: uid, label: String(mission.mission_name ?? "").trim() || uid });
    });
  const currentMissionUid = checklistDetailMissionUid.value;
  if (currentMissionUid && !seen.has(currentMissionUid)) {
    options.push({ value: currentMissionUid, label: `${currentMissionUid} (Unavailable)` });
  }
  return options;
});

const checklistLinkMissionActionLabel = computed(() =>
  checklistLinkMissionSelectionUid.value.trim() ? "Link Mission" : "Clear Link"
);

const canSubmitChecklistMissionLink = computed(() => {
  const checklistUid = String(checklistDetailRecord.value?.uid ?? "").trim();
  if (!checklistUid) return false;
  return checklistLinkMissionSelectionUid.value.trim() !== checklistDetailMissionUid.value;
});

const checklistTemplateSelectOptions = computed(() =>
  checklistTemplateOptions.value.map((entry) => ({
    value: buildChecklistTemplateSelectionKey(entry.uid, entry.source_type),
    label: entry.source_type === "csv_import" ? `${entry.name} (${entry.columns} columns, CSV import)` : entry.name
  }))
);

const selectedChecklistTemplateOption = computed(() => {
  const { uid, sourceType } = parseChecklistTemplateSelectionKey(checklistTemplateSelectionKey.value);
  if (!uid || !sourceType) return null;
  return checklistTemplateOptions.value.find((entry) => entry.uid === uid && entry.source_type === sourceType) ?? null;
});

const filteredChecklistTemplates = computed(() => {
  const sorted = [...checklistTemplateOptions.value].sort((left, right) => left.name.localeCompare(right.name));
  const needle = checklistSearchNeedle.value;
  if (!needle) return sorted;
  return sorted.filter((template) =>
    [template.name, template.description, template.owner, template.source_type].join(" ").toUpperCase().includes(needle)
  );
});

const selectedChecklistTemplateEditorOption = computed(() => {
  const uid = checklistTemplateEditorSelectionUid.value.trim();
  const sourceType = checklistTemplateEditorSelectionSourceType.value;
  if (!uid || !sourceType) return null;
  return checklistTemplateOptions.value.find((entry) => entry.uid === uid && entry.source_type === sourceType) ?? null;
});

const checklistTemplateEditorTitle = computed(() => {
  if (checklistTemplateEditorMode.value === "create") return "New Checklist Template";
  if (checklistTemplateEditorMode.value === "csv_readonly") return "CSV Import Template (Read Only)";
  return "Checklist Template Editor";
});

const checklistTemplateEditorSubtitle = computed(() => {
  if (checklistTemplateEditorMode.value === "create") return "Build a new server template with metadata and ordered columns.";
  if (checklistTemplateEditorMode.value === "csv_readonly") return "CSV-derived entries are read-only until converted into a server template.";
  return "Edit template metadata and columns. Save updates or save as new.";
});

const checklistTemplateEditorStatusLabel = computed(() => {
  if (checklistTemplateEditorSaving.value) return "Saving...";
  if (checklistTemplateEditorMode.value === "csv_readonly") return "Read-only CSV entry";
  if (checklistTemplateEditorMode.value === "create") return checklistTemplateEditorDirty.value ? "Draft not saved" : "Blank template draft";
  return checklistTemplateEditorDirty.value ? "Unsaved changes" : "Saved";
});

const canAddChecklistTemplateColumn = computed(() => !isChecklistTemplateDraftReadonly.value && !checklistTemplateEditorSaving.value);
const canSaveChecklistTemplateDraft = computed(
  () =>
    checklistTemplateEditorMode.value === "edit" &&
    !isChecklistTemplateDraftReadonly.value &&
    checklistTemplateDraftTemplateUid.value.trim().length > 0 &&
    checklistTemplateEditorDirty.value &&
    !checklistTemplateEditorSaving.value
);
const canSaveChecklistTemplateDraftAsNew = computed(
  () =>
    checklistTemplateEditorMode.value !== "csv_readonly" &&
    !checklistTemplateEditorSaving.value &&
    checklistTemplateDraftName.value.trim().length > 0
);
const canCloneChecklistTemplateDraft = computed(
  () => checklistTemplateEditorMode.value === "edit" && checklistTemplateDraftTemplateUid.value.trim().length > 0 && !checklistTemplateEditorSaving.value
);
const canArchiveChecklistTemplateDraft = computed(
  () => checklistTemplateEditorMode.value === "edit" && checklistTemplateDraftTemplateUid.value.trim().length > 0 && !checklistTemplateEditorSaving.value
);
const canConvertChecklistTemplateDraft = computed(
  () => checklistTemplateEditorMode.value === "csv_readonly" && checklistTemplateEditorSelectionUid.value.trim().length > 0 && !checklistTemplateEditorSaving.value
);
const canDeleteChecklistTemplateDraft = computed(() => {
  const selected = selectedChecklistTemplateEditorOption.value;
  if (!selected || checklistTemplateEditorSaving.value) return false;
  return !checklistTemplateDeleteBusyByUid.value[selected.uid];
});

const loadWorkspace = async () => {
  try {
    const [missionData, checklistPayload, templatePayload] = await Promise.all([
      get<MissionRaw[]>(endpoints.r3aktMissions),
      get<{ checklists?: ChecklistRaw[] }>(endpoints.checklists),
      get<{ templates?: TemplateRaw[] }>(endpoints.checklistTemplates)
    ]);
    missions.value = toArray<MissionRaw>(missionData)
      .map((entry) => {
        const uid = String(entry.uid ?? "").trim();
        if (!uid) return null;
        return { uid, mission_name: String(entry.mission_name ?? uid) };
      })
      .filter((entry): entry is Mission => entry !== null);
    checklistRecords.value = toArray<ChecklistRaw>(checklistPayload.checklists);
    templateRecords.value = toArray<TemplateRaw>(templatePayload.templates);
    const activeDetailUid = String(checklistDetailUid.value ?? "").trim();
    if (activeDetailUid) {
      try {
        await hydrateChecklistRecord(activeDetailUid);
      } catch (error) {
        handleApiError(error, "Checklist detail refresh failed");
      }
    }
  } catch (error) {
    handleApiError(error, "Unable to load checklist workspace");
  }
};

const {
  startNewChecklistTemplateDraft,
  selectChecklistTemplateForEditor,
  syncChecklistTemplateEditorSelection,
  saveChecklistTemplateDraft,
  saveChecklistTemplateDraftAsNew,
  cloneChecklistTemplateDraft,
  archiveChecklistTemplateDraft,
  convertChecklistTemplateDraftToServerTemplate,
  deleteChecklistTemplateDraft
} = useChecklistTemplateCrud({
  buildTimestampTag,
  loadWorkspace,
  pushToast: (message, tone) => toastStore.push(message, tone),
  handleApiError,
  confirmDelete: (message) => window.confirm(message),
  defaultSourceIdentity: DEFAULT_SOURCE_IDENTITY,
  checklistTemplateOptions,
  selectedChecklistTemplateEditorOption,
  checklistTemplateEditorMode,
  checklistTemplateEditorHydrating,
  checklistTemplateEditorSelectionUid,
  checklistTemplateEditorSelectionSourceType,
  checklistTemplateDraftTemplateUid,
  checklistTemplateDraftName,
  checklistTemplateDraftDescription,
  checklistTemplateDraftColumns,
  checklistTemplateEditorDirty,
  checklistTemplateEditorSaving,
  checklistTemplateSelectionUid,
  checklistTemplateDeleteBusyByUid,
  templateRecords,
  checklistRecords,
  selectedChecklistUid,
  checklistDetailUid,
  canSaveChecklistTemplateDraft,
  canSaveChecklistTemplateDraftAsNew,
  canCloneChecklistTemplateDraft,
  canArchiveChecklistTemplateDraft,
  canConvertChecklistTemplateDraft,
  canDeleteChecklistTemplateDraft,
  normalizeChecklistTemplateDraftColumns,
  createBlankChecklistTemplateDraftColumns,
  validateChecklistTemplateDraftPayload,
  toChecklistTemplateColumnPayload
});

const openChecklistDetailView = async (checklistUid: string) => {
  const uid = String(checklistUid ?? "").trim();
  if (!uid) return;
  checklistDetailUid.value = uid;
  try {
    await hydrateChecklistRecord(uid);
  } catch (error) {
    handleApiError(error, "Unable to load checklist details");
  }
};

const closeChecklistDetailView = () => {
  checklistLinkMissionModalOpen.value = false;
  checklistDetailUid.value = "";
  checklistCsvImportView.value = false;
};

const navigateToChecklistTemplateList = () => {
  checklistCsvImportView.value = false;
  clearCsvUpload();
};

const createChecklistFromDetailTemplate = () => {
  const detailUid = checklistDetailRecord.value?.uid ?? "";
  if (!detailUid) return;
  const selectedOption = checklistTemplateOptions.value.find((entry) => entry.uid === detailUid) ?? null;
  if (selectedOption) {
    checklistTemplateSelectionKey.value = buildChecklistTemplateSelectionKey(selectedOption.uid, selectedOption.source_type);
  }
  try {
    openChecklistTemplateModal();
  } catch (error) {
    handleApiError(error, "Unable to open checklist template selector");
  }
};

const openChecklistCreationModal = () => {
  try {
    openChecklistTemplateModal();
  } catch (error) {
    handleApiError(error, "Unable to open checklist template selector");
  }
};

const openChecklistMissionLinkModal = () => {
  const checklist = checklistDetailRecord.value;
  if (!checklist?.uid) {
    toastStore.push("Select a checklist first", "warning");
    return;
  }
  const currentMissionUid = String(checklist.mission_uid ?? "").trim();
  if (currentMissionUid) {
    checklistLinkMissionSelectionUid.value = currentMissionUid;
  } else {
    const preferredMissionUid = missions.value[0]?.uid ?? "";
    const missionExists = missions.value.some((mission) => mission.uid === preferredMissionUid);
    checklistLinkMissionSelectionUid.value = missionExists ? preferredMissionUid : "";
  }
  checklistLinkMissionModalOpen.value = true;
};

const closeChecklistMissionLinkModal = () => {
  if (checklistLinkMissionSubmitting.value) return;
  checklistLinkMissionModalOpen.value = false;
};

const showChecklistFilterNotice = () => {
  toastStore.push("Checklist filter presets can be added from this workspace", "info");
};

const setChecklistWorkspaceView = (view: "active" | "templates") => {
  checklistLinkMissionModalOpen.value = false;
  checklistCsvImportView.value = false;
  clearCsvUpload();
  checklistWorkspaceView.value = view;
  if (view === "templates") {
    checklistDetailUid.value = "";
    syncChecklistTemplateEditorSelection();
  }
};

const openTemplateBuilderFromChecklist = () => {
  setChecklistWorkspaceView("templates");
};

const openChecklistImportFromChecklist = () => {
  checklistCsvImportView.value = true;
  checklistTemplateEditorSelectionUid.value = "";
  checklistTemplateEditorSelectionSourceType.value = "";
};

const closeChecklistImportView = () => {
  checklistCsvImportView.value = false;
  clearCsvUpload();
};

const importChecklistFromCsvAction = async () => {
  if (!csvImportBase64.value || !csvImportHeaders.value.length || !csvImportRows.value.length) {
    throw new Error("Upload a CSV file before importing");
  }
  checklistCsvImportLoading.value = true;
  try {
    const baseName = (csvImportFilename.value || "CSV Template").replace(/\.csv$/i, "").trim() || "CSV Template";
    const imported = await importChecklistCsv({
      csvFilename: csvImportFilename.value || `${baseName}.csv`,
      csvBase64: csvImportBase64.value,
      sourceIdentity: DEFAULT_SOURCE_IDENTITY
    });
    upsertChecklistRecord(imported);
    const importedUid = String(imported.uid ?? "").trim();
    if (importedUid) {
      checklistCsvImportView.value = false;
      clearCsvUpload();
      syncChecklistTemplateEditorSelection(importedUid, "csv_import");
      toastStore.push("Template imported from CSV", "success");
    }
  } finally {
    checklistCsvImportLoading.value = false;
  }
};

const deleteChecklistFromDetail = async () => {
  if (checklistDeleteBusy.value) return;
  const checklistUid = String(checklistDetailRecord.value?.uid ?? "").trim();
  if (!checklistUid) {
    toastStore.push("Select a checklist first", "warning");
    return;
  }
  const checklistName = String(checklistDetailRecord.value?.name ?? checklistUid).trim() || checklistUid;
  if (!window.confirm(`Delete checklist "${checklistName}"?`)) return;
  checklistDeleteBusy.value = true;
  try {
    await deleteChecklistByUid(checklistUid);
    removeChecklistRecord(checklistUid);
    checklistDetailUid.value = "";
    checklistLinkMissionModalOpen.value = false;
    toastStore.push("Checklist removed", "success");
  } catch (error) {
    handleApiError(error, "Unable to remove checklist");
  } finally {
    checklistDeleteBusy.value = false;
  }
};

const submitChecklistMissionLink = async () => {
  if (checklistLinkMissionSubmitting.value) return;
  const checklistUid = String(checklistDetailRecord.value?.uid ?? "").trim();
  if (!checklistUid) {
    toastStore.push("Select a checklist first", "warning");
    return;
  }
  if (!canSubmitChecklistMissionLink.value) {
    checklistLinkMissionModalOpen.value = false;
    return;
  }
  checklistLinkMissionSubmitting.value = true;
  const missionUid = checklistLinkMissionSelectionUid.value.trim();
  try {
    const updated = await linkChecklistToMission(checklistUid, missionUid || null);
    upsertChecklistRecord(updated);
    checklistDetailUid.value = checklistUid;
    checklistLinkMissionModalOpen.value = false;
    toastStore.push(missionUid ? "Checklist linked to mission" : "Checklist mission link cleared", "success");
  } catch (error) {
    handleApiError(error, "Unable to link checklist to mission");
  } finally {
    checklistLinkMissionSubmitting.value = false;
  }
};

const addChecklistTaskFromDetail = async () => {
  const checklist = checklistDetailRecord.value;
  if (!checklist?.uid) {
    toastStore.push("Select a checklist first", "warning");
    return;
  }
  try {
    const nextNumber = checklistDetailRows.value.reduce((max, row) => Math.max(max, row.number), 0) + 1;
    const payload: Record<string, unknown> = { number: nextNumber };
    const dueDraft = String(checklistTaskDueDraft.value ?? "").trim();
    if (dueDraft.length > 0) {
      const parsedDue = Number(dueDraft);
      if (Number.isFinite(parsedDue)) payload.due_relative_minutes = Math.trunc(parsedDue);
    }
    const updated = await addChecklistTask(checklist.uid, payload);
    upsertChecklistRecord(updated);
    toastStore.push("Checklist task added", "success");
  } catch (error) {
    handleApiError(error, "Unable to add checklist task");
  }
};

const toggleChecklistTaskDone = async (row: { task_uid: string; done: boolean }) => {
  const checklist = checklistDetailRaw.value;
  const checklistUid = String(checklist?.uid ?? "").trim();
  const taskUid = String(row.task_uid ?? "").trim();
  if (!checklistUid || !taskUid) {
    toastStore.push("Unable to update task status", "warning");
    return;
  }
  if (checklistTaskStatusBusyByTaskUid.value[taskUid]) return;
  checklistTaskStatusBusyByTaskUid.value = { ...checklistTaskStatusBusyByTaskUid.value, [taskUid]: true };
  try {
    const userStatus = row.done ? "PENDING" : "COMPLETE";
    const updated = await updateChecklistTaskStatus(checklistUid, taskUid, userStatus, DEFAULT_SOURCE_IDENTITY);
    upsertChecklistRecord(updated);
    toastStore.push("Task status updated", "success");
  } catch (error) {
    handleApiError(error, "Unable to update task status");
  } finally {
    const next = { ...checklistTaskStatusBusyByTaskUid.value };
    delete next[taskUid];
    checklistTaskStatusBusyByTaskUid.value = next;
  }
};

const openChecklistTemplateModal = () => {
  checklistTemplateNameDraft.value = buildChecklistDraftName();
  if (!checklistTemplateOptions.value.length) {
    checklistTemplateSelectionKey.value = "";
    checklistTemplateModalOpen.value = true;
    return;
  }
  if (!selectedChecklistTemplateOption.value) {
    const firstOption = checklistTemplateOptions.value[0];
    checklistTemplateSelectionKey.value = buildChecklistTemplateSelectionKey(firstOption.uid, firstOption.source_type);
  }
  checklistTemplateModalOpen.value = true;
};

const closeChecklistTemplateModal = () => {
  if (checklistTemplateSubmitting.value) return;
  checklistTemplateModalOpen.value = false;
};

const createChecklistFromSelectedTemplateAction = async () => {
  const { uid: selectionUid, sourceType: selectionSourceType } = parseChecklistTemplateSelectionKey(
    checklistTemplateSelectionKey.value
  );
  if (!selectionUid || !selectionSourceType) throw new Error("Select a checklist template");
  const selectedTemplate = checklistTemplateOptions.value.find(
    (entry) => entry.uid === selectionUid && entry.source_type === selectionSourceType
  );
  if (!selectedTemplate) throw new Error("Selected checklist template could not be found");
  const missionUid = checklistDetailRecord.value?.mission_uid || undefined;
  const checklistName = checklistTemplateNameDraft.value.trim() || buildChecklistDraftName();

  let created: ChecklistRaw;
  if (selectedTemplate.source_type === "template") {
    created = await createChecklistFromTemplate({
      templateUid: selectionUid,
      missionUid,
      name: checklistName,
      sourceIdentity: DEFAULT_SOURCE_IDENTITY
    });
  } else {
    let sourceChecklist = checklistRecords.value.find((entry) => String(entry.uid ?? "").trim() === selectionUid);
    try {
      const hydrated = await hydrateChecklistRecord(selectionUid);
      if (hydrated) sourceChecklist = hydrated;
    } catch (error) {
      if (!sourceChecklist) throw error;
    }
    if (!sourceChecklist) throw new Error("Selected CSV template could not be found");
    const columnsPayload = toChecklistTemplateColumnPayload(
      normalizeChecklistTemplateDraftColumns(toArray(sourceChecklist.columns))
    );
    created = await createChecklistRunFromCsvImport({
      sourceChecklist,
      checklistName,
      missionUid,
      sourceIdentity: DEFAULT_SOURCE_IDENTITY,
      columnsPayload,
      hydrateChecklist: hydrateChecklistRecord
    });
  }

  const createdUid = String(created.uid ?? "").trim();
  if (createdUid) {
    upsertChecklistRecord(created);
    checklistDetailUid.value = createdUid;
    checklistWorkspaceView.value = "active";
  }
};

const submitChecklistTemplateSelection = async () => {
  if (checklistTemplateSubmitting.value) return;
  checklistTemplateSubmitting.value = true;
  try {
    await createChecklistFromSelectedTemplateAction();
    checklistTemplateModalOpen.value = false;
    toastStore.push("Checklist run created", "success");
  } catch (error) {
    handleApiError(error, "Unable to create checklist run");
  } finally {
    checklistTemplateSubmitting.value = false;
  }
};

watch(
  [checklistTemplateDraftName, checklistTemplateDraftDescription, checklistTemplateDraftColumns],
  () => {
    if (checklistTemplateEditorHydrating.value || checklistTemplateEditorMode.value === "csv_readonly") return;
    checklistTemplateEditorDirty.value = true;
  },
  { deep: true }
);
watch(
  checklistTemplateOptions,
  (entries) => {
    if (checklistTemplateSelectionKey.value && !selectedChecklistTemplateOption.value) {
      const firstOption = entries[0];
      checklistTemplateSelectionKey.value = firstOption
        ? buildChecklistTemplateSelectionKey(firstOption.uid, firstOption.source_type)
        : "";
    }
    const selected = selectedChecklistTemplateEditorOption.value;
    if (selected) return;
    if (!entries.length) {
      if (checklistWorkspaceView.value === "templates") startNewChecklistTemplateDraft();
      return;
    }
    if (checklistTemplateEditorMode.value === "create") return;
    const first = entries[0];
    selectChecklistTemplateForEditor(first.uid, first.source_type);
  },
  { immediate: true }
);
watch(
  checklistWorkspaceView,
  (view) => {
    if (view !== "templates") return;
    if (checklistTemplateOptions.value.length) syncChecklistTemplateEditorSelection();
    else startNewChecklistTemplateDraft();
  },
  { immediate: true }
);
watch(
  missionScopedChecklists,
  (entries) => {
    if (checklistDetailUid.value && !entries.some((entry) => entry.uid === checklistDetailUid.value)) {
      checklistDetailUid.value = "";
    }
  },
  { immediate: true }
);

onMounted(() => {
  loadWorkspace().catch((error) => {
    handleApiError(error, "Unable to load checklist workspace");
  });
});
</script>

<style scoped src="./styles/ChecklistsPage.css"></style>
