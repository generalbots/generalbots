"use strict";

var fs = require("fs");
var path = require("path");
var child = require("child_process");

var root = path.resolve(__dirname, "..", "..", "..", "..");
var target = process.env.GB_RESTORE_PATH || path.join(
    root, "desktop", "os", "data-protection", "extra", "usr", "local",
    "libexec", "gb-data", "restore.sh"
);

var pass = 0, fail = 0;
function check(name, ok) {
    if (ok) { pass++; console.log("[PASS] " + name); }
    else { fail++; console.log("[FAIL] " + name); }
}
function finish() {
    console.log("TOTAL: " + (pass + fail) + " | PASS: " + pass + " | FAIL: " + fail);
    process.exitCode = fail === 0 ? 0 : 1;
}

var src;
try {
    src = fs.readFileSync(target, "utf8");
    check("restore.sh readable: " + path.relative(root, target), true);
} catch (e) {
    check("restore.sh readable: " + target, false);
    finish();
    process.exit(1);
}

check("validate_path_arg() function is defined", /validate_path_arg\(\)\s*\{/.test(src));
check("--snapshot parsing calls validate_path_arg", /validate_path_arg\s+"--snapshot"/.test(src));
check("--archive parsing calls validate_path_arg", /validate_path_arg\s+"--archive"/.test(src));

var vStart = src.indexOf("validate_path_arg()");
var vEnd = vStart >= 0 ? src.indexOf("\n}", vStart) : -1;
var vBody = vStart >= 0 ? src.slice(vStart, vEnd >= 0 ? vEnd : src.length) : "";
[
    ["single quote", /\*"'"\*/],
    ["double quote", /\*'"'\*/],
    ["dollar", /\*'\$'\*/],
    ["backtick", /\*'`'\*/],
    ["semicolon", /\*';'\*/],
    ["pipe", /\*'\|'\*/],
    ["ampersand", /\*'&'\*/],
    ["newline", /\$'\\n'/]
].forEach(function (entry) {
    check("metacharacter list covers " + entry[0], entry[1].test(vBody));
});

try {
    child.execFileSync("bash", ["-n", target], { stdio: "pipe" });
    check("bash -n syntax check", true);
} catch (e) {
    check("bash -n syntax check", false);
}

var aStart = src.indexOf("restore_archive()");
var aEnd = aStart >= 0 ? src.indexOf("\nmain()", aStart) : -1;
var aBody = aStart >= 0 ? src.slice(aStart, aEnd >= 0 ? aEnd : src.length) : "";
var snapAt = aBody.indexOf("btrfs subvolume snapshot");
var gpgAt = aBody.search(/gpg[^\n]*\|\s*tar/);
check("restore_archive() takes a btrfs safety snapshot", snapAt >= 0);
check("restore_archive() has a gpg | tar decrypt pipeline", gpgAt >= 0);
check("safety snapshot precedes the gpg | tar write", snapAt >= 0 && gpgAt >= 0 && snapAt < gpgAt);

finish();
