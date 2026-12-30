## Default Permission

### Default Permissions

This permission set configures what kind of
database operations are available from the sql plugin.

### Granted Permissions

All reading related operations are enabled.
Also allows to load or close a connection.

#### This default permission set includes the following:

- `allow-close`
- `allow-load`
- `allow-select`

## Permission Table

<table>
<tr>
<th>Identifier</th>
<th>Description</th>
</tr>


<tr>
<td>

`sql:allow-begin-transaction`

</td>
<td>

Enables the begin_transaction command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`sql:deny-begin-transaction`

</td>
<td>

Denies the begin_transaction command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`sql:allow-close`

</td>
<td>

Enables the close command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`sql:deny-close`

</td>
<td>

Denies the close command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`sql:allow-commit-transaction`

</td>
<td>

Enables the commit_transaction command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`sql:deny-commit-transaction`

</td>
<td>

Denies the commit_transaction command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`sql:allow-execute`

</td>
<td>

Enables the execute command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`sql:deny-execute`

</td>
<td>

Denies the execute command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`sql:allow-load`

</td>
<td>

Enables the load command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`sql:deny-load`

</td>
<td>

Denies the load command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`sql:allow-rollback-transaction`

</td>
<td>

Enables the rollback_transaction command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`sql:deny-rollback-transaction`

</td>
<td>

Denies the rollback_transaction command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`sql:allow-select`

</td>
<td>

Enables the select command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`sql:deny-select`

</td>
<td>

Denies the select command without any pre-configured scope.

</td>
</tr>
</table>
