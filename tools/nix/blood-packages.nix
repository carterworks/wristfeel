{ runCommand, git, blood }:

# Blood's own packages as a repository that Blood can fetch from. Until a release fixes
# https://github.com/anomalyco/blood/issues/229, `ui` names its libraries in inline assembly, which Blood
# refuses to compile in a fetched package. Clang writes the same records for this pragma.
runCommand "blood-packages-${blood.version}" { nativeBuildInputs = [ git ]; } ''
  mkdir $out
  cd $out
  cp -r --no-preserve=mode ${blood.src}/. .
  patch -p1 < ${./blood-ui-229.patch}
  export HOME=$TMPDIR
  export GIT_AUTHOR_DATE="@0 +0000" GIT_COMMITTER_DATE="@0 +0000"
  git init -q --initial-branch=main .
  git config user.name blood
  git config user.email blood@localhost
  git add --force .
  git commit -q -m "Blood ${blood.version}"
  git tag v${blood.version}
  rm -rf .git/hooks .git/logs
''
