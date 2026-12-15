use super::*;

pub async fn handle_legal_detail_page(
    State(_pool): State<Arc<DbPool>>,
    Path(doc_id): Path<Uuid>,
) -> Html<String> {
    let doc_id_safe = doc_id;
    let html = format!(r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>Legal Document</title>
<style>
* {{ box-sizing: border-box; margin: 0; padding: 0; }}
body {{ font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif; background: #f5f5f5; }}
.container {{ max-width: 1000px; margin: 0 auto; padding: 24px; }}
.back-link {{ color: #0066cc; text-decoration: none; display: inline-block; margin-bottom: 16px; }}
.document-header {{ background: white; border-radius: 12px; padding: 32px; margin-bottom: 24px; box-shadow: 0 2px 8px rgba(0,0,0,0.08); }}
.document-title {{ font-size: 28px; font-weight: 600; margin-bottom: 16px; }}
.document-meta {{ display: flex; gap: 24px; color: #666; margin-bottom: 16px; flex-wrap: wrap; }}
.document-status {{ display: inline-block; padding: 6px 16px; border-radius: 20px; font-size: 13px; font-weight: 500; }}
.status-active {{ background: #e8f5e9; color: #2e7d32; }}
.status-draft {{ background: #f5f5f5; color: #666; }}
.status-review {{ background: #fff3e0; color: #ef6c00; }}
.status-expired {{ background: #ffebee; color: #c62828; }}
.document-actions {{ display: flex; gap: 12px; margin-top: 20px; }}
.btn {{ padding: 10px 20px; border: none; border-radius: 8px; cursor: pointer; font-size: 14px; font-weight: 500; }}
.btn-primary {{ background: #0066cc; color: white; }}
.btn-outline {{ background: white; border: 1px solid #ddd; color: #333; }}
.btn-danger {{ background: #ffebee; color: #c62828; }}
.document-content {{ background: white; border-radius: 12px; padding: 32px; box-shadow: 0 2px 8px rgba(0,0,0,0.08); }}
#editorCard {{ margin-top: 24px; }}
.edit-title, .edit-content {{ width: 100%; padding: 12px; border: 1px solid #ddd; border-radius: 8px; font-size: 14px; margin-bottom: 12px; font-family: inherit; }}
.edit-content {{ min-height: 280px; }}
.content-body {{ line-height: 1.8; color: #333; }}
.content-body h2 {{ margin: 24px 0 12px; font-size: 20px; }}
.content-body h3 {{ margin: 20px 0 10px; font-size: 16px; }}
.content-body p {{ margin-bottom: 16px; }}
.content-body ul, .content-body ol {{ margin-bottom: 16px; padding-left: 24px; }}
.content-body li {{ margin-bottom: 8px; }}
.version-history {{ background: white; border-radius: 12px; padding: 24px; margin-top: 24px; box-shadow: 0 2px 8px rgba(0,0,0,0.08); }}
.version-item {{ display: flex; justify-content: space-between; align-items: center; padding: 12px 0; border-bottom: 1px solid #f0f0f0; }}
.version-item:last-child {{ border-bottom: none; }}
.version-info {{ font-size: 14px; }}
.version-date {{ color: #666; font-size: 13px; }}
</style>
<script src="/suite/js/gb-open.js?v=1"></script>
</head>
<body>
<div class="container">
<a href="/suite/legal" class="back-link">← Back to Legal Documents</a>
<div class="document-header">
<h1 class="document-title" id="docTitle">Loading...</h1>
<div class="document-meta">
<span id="docType">Document</span>
<span id="docVersion">Version 1.0</span>
<span id="docUpdated">Updated: -</span>
<span id="docExpiry"></span>
</div>
<span class="document-status status-draft" id="docStatus">Draft</span>
<div class="document-actions">
<button class="btn btn-primary" onclick="toggleEdit()">Edit Document</button>
<button class="btn btn-outline" onclick="downloadPdf()">Download PDF</button>
<button class="btn btn-outline" onclick="viewHistory()">Version History</button>
<button class="btn btn-danger" onclick="deleteDocument()">Delete</button>
</div>
</div>
<div class="document-content">
<div class="content-body" id="docContent">
<p>Loading document content...</p>
</div>
</div>
<div class="document-content" id="editorCard" style="display: none;">
<h3 style="margin-bottom: 16px;">Edit Document</h3>
<input type="text" class="edit-title" id="editTitle" placeholder="Document title">
<textarea class="edit-content" id="editContent" placeholder="Document content"></textarea>
<div class="document-actions">
<button class="btn btn-primary" onclick="saveDocument()">Save</button>
<button class="btn btn-outline" onclick="toggleEdit()">Cancel</button>
</div>
</div>
<div class="version-history" id="versionHistory" style="display: none;">
<h3 style="margin-bottom: 16px;">Version History</h3>
<div id="versionList"></div>
</div>
</div>
<script>
const docId = '{doc_id_safe}';
let currentDoc = null;

async function loadDocument() {{
try {{
const response = await fetch(`/api/legal/documents/${{docId}}`);
if (!response.ok) throw new Error('HTTP ' + response.status);
const doc = await response.json();
if (!doc) {{
document.getElementById('docContent').innerHTML = '<p>Document not found in this workspace.</p>';
return;
}}
currentDoc = doc;
document.getElementById('docTitle').textContent = doc.title;
document.getElementById('docType').textContent = doc.document_type || 'Document';
document.getElementById('docVersion').textContent = `Version ${{doc.version || '1.0'}}`;
document.getElementById('docUpdated').textContent = `Updated: ${{formatDate(doc.updated_at)}}`;
document.getElementById('docExpiry').textContent = doc.expiry_date ? `Expires: ${{formatDate(doc.expiry_date)}}` : '';

const status = doc.status || 'draft';
const statusEl = document.getElementById('docStatus');
statusEl.textContent = status.charAt(0).toUpperCase() + status.slice(1);
statusEl.className = `document-status status-${{status}}`;

document.getElementById('docContent').innerHTML = doc.content || '<p>No content available</p>';
}} catch (e) {{
console.error('Failed to load document:', e);
document.getElementById('docContent').innerHTML = '<p>Could not load this document.</p>';
}}
}}

function formatDate(dateStr) {{
if (!dateStr) return 'Never';
const date = new Date(dateStr);
if (isNaN(date.getTime())) return 'Never';
return date.toLocaleDateString();
}}

function toggleEdit() {{
const card = document.getElementById('editorCard');
if (card.style.display !== 'none') {{ card.style.display = 'none'; return; }}
if (!currentDoc) return;
document.getElementById('editTitle').value = currentDoc.title || '';
document.getElementById('editContent').value = currentDoc.content || '';
card.style.display = 'block';
card.scrollIntoView({{ behavior: 'smooth' }});
}}

async function saveDocument() {{
if (!currentDoc) return;
const identifier = currentDoc.slug || currentDoc.id;
try {{
const response = await fetch(`/api/legal/documents/${{identifier}}`, {{
method: 'PUT',
headers: {{ 'Content-Type': 'application/json' }},
body: JSON.stringify({{
title: document.getElementById('editTitle').value,
content: document.getElementById('editContent').value
}})
}});
if (!response.ok) throw new Error('HTTP ' + response.status);
document.getElementById('editorCard').style.display = 'none';
await loadDocument();
}} catch (e) {{
alert('Failed to save document: ' + e.message);
}}
}}

function downloadPdf() {{
if (window.GBOpen) window.GBOpen.external(`/api/legal/documents/${{docId}}/pdf`);
}}

async function viewHistory() {{
const history = document.getElementById('versionHistory');
if (history.style.display !== 'none') {{ history.style.display = 'none'; return; }}
history.style.display = 'block';
const list = document.getElementById('versionList');
list.innerHTML = '<p>Loading...</p>';
try {{
const response = await fetch(`/api/legal/documents/${{docId}}/versions`);
if (!response.ok) throw new Error('HTTP ' + response.status);
const versions = await response.json();
if (!versions.length) {{ list.innerHTML = '<p>No earlier versions yet.</p>'; return; }}
list.innerHTML = versions.map(v => `
<div class="version-item">
<span class="version-info">Version ${{v.version}}</span>
<span class="version-date">${{formatDate(v.created_at)}}</span>
</div>`).join('');
}} catch (e) {{
list.innerHTML = '<p>Could not load version history.</p>';
}}
}}

async function deleteDocument() {{
if (!confirm('Are you sure you want to delete this document? This action cannot be undone.')) return;
try {{
const response = await fetch(`/api/legal/documents/${{docId}}`, {{ method: 'DELETE' }});
if (!response.ok) throw new Error('HTTP ' + response.status);
window.location = '/suite/legal';
}} catch (e) {{
alert('Failed to delete document: ' + e.message);
}}
}}

loadDocument();
</script>
</body>
</html>"#);
Html(html)
}
