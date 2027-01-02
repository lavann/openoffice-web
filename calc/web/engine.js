'use strict';

// The same command handler runs in a dedicated worker and in environments without workers.
async function createEngine(binary) {
  const wasm = (await WebAssembly.instantiate(binary, {})).instance.exports;
  wasm.wb_enable_browser_filter_refresh();
  const decoder = new TextDecoder();
  const bytes = () => new Uint8Array(wasm.memory.buffer, wasm.out_ptr(), wasm.out_len());
  const text = () => decoder.decode(bytes());
  return function execute({ name, args, input, duringFilterRefresh = false }) {
    const d = new Date();
    wasm.wb_now(d.getTime() - d.getTimezoneOffset() * 60000);
    let result;
    if (input) {
      const ptr = wasm.calc_alloc(input.byteLength);
      try {
        new Uint8Array(wasm.memory.buffer, ptr, input.byteLength).set(input);
        result = wasm[name](...args, ptr, input.byteLength);
      } finally {
        wasm.calc_free(ptr, input.byteLength);
      }
    } else {
      result = wasm[name](...args);
    }
    if ((name === 'wb_picture' || name === 'wb_save' || name === 'wb_template_copy' || name === 'wb_compatible_copy' || name === 'wb_xlsx' || name === 'wb_layout_xlsx' || name === 'wb_export_table' || name === 'wb_export_pivot' || name === 'wb_export_chart') && result) return { result, bytes: bytes().slice(), revision:wasm.wb_revision() };
    if (name === 'wb_excel_style_cells' || name === 'wb_version_part' || name === 'wb_current_copy' ||
        name === 'wb_versioned_copy' || name === 'wb_exclude_version')
      return result ? { result, bytes: bytes().slice() } : { result, text: text() };
    if ((name === 'wb_display_xml' || name === 'wb_chart_xml') && !result) return { result, text: '' };
    const output = ['wb_info', 'wb_opening_results', 'wb_group_decision', 'wb_record_checked', 'wb_heading_names', 'wb_check_visible_paste', 'wb_masked_inputs', 'wb_move_inputs', 'wb_check_move', 'wb_visible_move', 'wb_validated_autofill', 'wb_validated_special', 'wb_copy_inputs', 'wb_check_paste', 'wb_formula_links', 'wb_error_links', 'wb_trace_levels', 'wb_view_formulas', 'wb_compare_formulas', 'wb_split_fields', 'wb_split_fixed', 'wb_split_column', 'wb_text_preview', 'wb_case_preview', 'wb_replacement_preview', 'wb_find', 'wb_goal_seek', 'wb_table_preview', 'wb_solve', 'wb_sum_proposal', 'wb_function_names', 'wb_chart_preview', 'wb_input', 'wb_region', 'wb_screen', 'wb_analysis_screen', 'wb_stat', 'wb_copy', 'wb_copy_row_mask', 'wb_display_xml', 'wb_chart_xml', 'wb_validation_formula', 'wb_style_formulas', 'wb_check_range_members', 'wb_check_literal_members', 'wb_range_list_choices', 'wb_range_list_search', 'wb_column_choices', 'wb_navigation_notes'];
    const failed = result < 0 || (!result && (name === 'wb_load' || name === 'wb_load_xlsx' || name === 'wb_save' || name === 'wb_template_copy' || name === 'wb_compatible_copy' || name === 'wb_xlsx' || name === 'wb_layout_xlsx' || name === 'wb_export_table' || name === 'wb_export_pivot' || name === 'wb_export_chart'));
    const reply = { result, revision: wasm.wb_revision(), text: failed || output.includes(name) ? text() : '' };
    if (!duringFilterRefresh && wasm.wb_filter_refresh_pending()) {
      wasm.wb_filter_refresh_jobs();
      reply.filterJobs = JSON.parse(text());
    }
    return reply;
  };
}

function serveEngine() {
  let ready;
  self.onmessage = async ({ data }) => {
    const { id, binary, command } = data;
    try {
      if (binary) ready = createEngine(binary);
      const execute = await ready;
      const reply = command ? execute(command) : {};
      self.postMessage({ id, reply }, reply.bytes ? [reply.bytes.buffer] : []);
    } catch (error) {
      self.postMessage({ id, error: error.message });
    }
  };
}

async function connectEngine(binary, report) {
  if (typeof Worker === 'undefined') return createEngine(binary);
  const source = createEngine.toString() + '\n(' + serveEngine.toString() + ')();';
  const url = URL.createObjectURL(new Blob([source], { type: 'text/javascript' }));
  let worker;
  try {
    worker = new Worker(url);
    let next = 0;
    const requests = new Map();
    let failed = false;
    const invoke = message => new Promise((resolve, reject) => {
      if (failed) return reject(new Error('The calculation worker stopped.'));
      const id = ++next;
      requests.set(id, { resolve, reject });
      worker.postMessage({ id, ...message });
    });
    worker.onmessage = ({ data }) => {
      const request = requests.get(data.id);
      if (!request) return;
      requests.delete(data.id);
      if (data.error) request.reject(new Error(data.error));
      else request.resolve(data.reply);
    };
    worker.onerror = event => {
      failed = true;
      const error = new Error(event.message || 'The calculation worker stopped.');
      for (const request of requests.values()) request.reject(error);
      requests.clear();
      if (next > 1) report(error.message, true);
    };
    await invoke({ binary });
    const execute=command=>invoke({command});
    execute.dispose=()=>{
      if (failed) return;
      failed=true;
      worker.terminate();
      for (const request of requests.values()) request.reject(new Error('Comparison closed.'));
      requests.clear();
    };
    return execute;
  } catch (error) {
    worker?.terminate();
    console.warn('Using the local calculation engine', error);
    return createEngine(binary);
  } finally {
    URL.revokeObjectURL(url);
  }
}
