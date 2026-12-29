let lines = "";
for t in tasks() {
    lines += "- [ ] " + t.text + " (" + t.path + ")\n";
}
create("Open tasks", lines);
say("Made a list of open tasks");
