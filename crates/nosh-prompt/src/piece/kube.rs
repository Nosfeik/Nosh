//! The context of Kubernetes that `kubectl` would use, and its namespace, from
//! the kubeconfigs in force. Its certificates and tokens are not kept.

use super::around::cloud::{COST, named};
use super::around::formats::{Tree, yaml};
use super::{Around, Does, Group, Icon, Kind, Opt, Said, Takes, Tones};
use nosh_config::Token;
use std::path::PathBuf;

pub const KIND: Kind = Kind {
    title: ["Kubernetes", "Kubernetes"],
    group: Group::Cloud,
    cost: COST,
    does: Does::Find(find),
    icon: Icon::new("\u{f10fe}")
        .before("⎈")
        .plain("⎈", "k8s")
        .needed(),
    tones: Tones::new(Token::Command),
    turn: 45,
    word: ["en", "in"],
    with: &[
        "kubectl",
        "helm",
        "helmfile",
        "kubens",
        "kubectx",
        "k9s",
        "oc",
        "istioctl",
        "stern",
        "flux",
        "argocd",
        "skaffold",
        "kustomize",
        "kubeseal",
        "cilium",
        "velero",
    ],
    vars: &["KUBECONFIG", "HELM_KUBECONTEXT", "HELM_NAMESPACE"],
    options: &[
        Opt::new("namespace", ["Namespace", "Namespace"], Takes::Flag, "true"),
        Opt::new(
            "long",
            ["Nombre completo", "Whole name"],
            Takes::Flag,
            "false",
        ),
    ],
    sample: "lab-admin/web",
    ..Kind::NEW
};

/// Files of a `KUBECONFIG` that are read.
const FILES: usize = 16;

fn find(around: &Around) -> Option<Said> {
    let files: Vec<PathBuf> = match around.var("KUBECONFIG") {
        Some(list) => list
            .split(':')
            .filter(|f| !f.is_empty())
            .map(|f| around.path(f))
            .collect(),
        None => vec![around.home().join(".kube/config")],
    };
    let texts = files
        .iter()
        .take(FILES)
        .filter_map(|file| around.glance(file));
    let trees: Vec<Tree> = texts.map(|text| yaml(&text)).collect();
    let (context, namespace) = in_force(&trees)?;
    let namespace = namespace.filter(|n| n != "default" && around.on("namespace"));
    let name = if around.on("long") {
        context
    } else {
        short(&context)
    };
    match namespace {
        Some(namespace) => named(&format!("{name}/{namespace}"), &name),
        None => named(&name, &name),
    }
}

/// The context and its namespace. Of each thing, the first file that says it.
fn in_force(trees: &[Tree]) -> Option<(String, Option<String>)> {
    let context = trees
        .iter()
        .find_map(|tree| tree.text(&["current-context"]))?;
    let mut all = trees
        .iter()
        .filter_map(|tree| tree.get("contexts"))
        .flat_map(Tree::each);
    let mine = all.find(|one| one.text(&["name"]) == Some(context));
    let namespace = mine.and_then(|one| one.text(&["context", "namespace"]));
    Some((context.to_owned(), namespace.map(str::to_owned)))
}

/// The cluster in the long names that the clouds give: `lab` out of
/// `arn:aws:eks:eu-west-1:123456789012:cluster/lab`, and `olmeca/lab` out of
/// `gke_olmeca_eu-west1_lab`, where the project is what tells one from another.
fn short(context: &str) -> String {
    if context.starts_with("arn:") {
        return context.rsplit('/').next().unwrap_or(context).to_owned();
    }
    let parts: Option<Vec<&str>> = context
        .strip_prefix("gke_")
        .map(|r| r.splitn(3, '_').collect());
    match parts.as_deref() {
        Some([project, _, cluster]) => format!("{project}/{cluster}"),
        _ => context.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::around::formats::tests::{Dice, broken};
    use super::super::around::tests::Folder;
    use super::*;
    use nosh_config::section::Piece;

    const ONE: &str = "\
contexts:
- context: {cluster: c, user: u}
  name: lab
- context:
    cluster: p
    namespace: web
  name: arn:aws:eks:eu-west-1:123456789012:cluster/olmeca-prod
current-context: lab
";

    #[test]
    fn the_context_in_force() {
        let dir = Folder::new("kube");
        let says = |vars: &[&str], own: &[&str]| dir.says(Piece::Kube, ".", vars, own);
        assert_eq!(says(&[], &[]), None);
        dir.write(".kube/config", ONE);
        assert_eq!(says(&[], &[]).unwrap().text, "lab");
        // The first one with a current context, and the contexts of all.
        dir.write(
            "other",
            "current-context: arn:aws:eks:eu-west-1:123456789012:cluster/olmeca-prod\n",
        );
        let list = ["KUBECONFIG=@/none:@/other:~/.kube/config"];
        let said = says(&list, &[]).unwrap();
        assert_eq!(said.text, "olmeca-prod/web");
        assert_eq!(said.short.as_deref(), Some("olmeca-prod"));
        assert_eq!(
            says(&list, &["namespace=false"]).unwrap().text,
            "olmeca-prod"
        );
        let said = says(&list, &["long=true"]).unwrap();
        assert!(said.text.starts_with("arn:aws:") && said.text.ends_with("olmeca-prod/web"));
        assert_eq!(short("gke_olmeca_eu-west1-b_lab_1"), "olmeca/lab_1");
        assert_eq!(short("gke_x"), "gke_x");
    }

    #[test]
    fn garbage() {
        let mut dice = Dice(5);
        for _ in 0..4000 {
            let trees = [yaml(&broken(ONE, &mut dice)), yaml(&broken(ONE, &mut dice))];
            if let Some((context, _)) = in_force(&trees) {
                let _ = short(&context);
            }
        }
    }
}
